use std::io;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use glyph_agent::{Event, Reader};
use glyph_editor::AgentEnd;
use smol::channel::{Receiver, Sender};
use smol::future::{self, FutureExt};
use smol::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use smol::process::{Child, ChildStdin, ChildStdout};

use super::accounts::{self, ConfigFolders};
use super::task::{ARGS, EXIT_WAIT, READ_CHUNK, STDERR_WAIT, read_errors, within, write};
use super::{AgentDone, processes};
use crate::lsp::{Groups, Tail, kill_group};
use crate::paths::create_private_dir;
use crate::workers::Spawner;

/// Without these the agent would run the hooks of the user's settings and
/// keep a conversation nobody had.
const ONLY_ASKED: [&str; 2] = ["--safe-mode", "--no-session-persistence"];
/// How long the first answers may take.
const FIRST_WAIT: Duration = Duration::from_secs(20);
/// How long the last one may take after them: the agent reads every
/// conversation of a week for it.
const LAST_WAIT: Duration = Duration::from_mins(2);

/// An agent that gets no prompt, only questions about usage.
pub(super) struct Asking<T> {
    pub(super) ask: u64,
    pub(super) program: PathBuf,
    /// The empty folder it runs in, made if missing.
    pub(super) folder: Option<PathBuf>,
    pub(super) account: Option<PathBuf>,
    pub(super) folders: ConfigFolders,
    pub(super) first: Vec<Vec<u8>>,
    pub(super) last: Option<Vec<u8>>,
    /// Closes when the agent is to end.
    pub(super) closed: Receiver<()>,
    pub(super) events: Spawner<T>,
    pub(super) groups: Groups,
    /// Dropped once nothing of the agent is left.
    pub(super) _left: Sender<()>,
}

enum Over {
    Answered,
    Closed,
    /// Its stdout ended.
    Silent,
    Late(Duration),
    Write(io::Error),
}

impl<T: From<AgentDone> + Send + 'static> Asking<T> {
    pub(super) async fn run(self) -> T {
        let end = self.serve().await.err();
        T::from(AgentDone::UsageOver { ask: self.ask, end })
    }

    async fn serve(&self) -> Result<(), AgentEnd> {
        if let Some(account) = &self.account {
            accounts::is_there(account).map_err(AgentEnd::NotStarted)?;
        }
        let folder = self
            .folder
            .as_ref()
            .ok_or_else(|| AgentEnd::NotStarted("there is no state directory".to_owned()))?;
        create_private_dir(folder).map_err(|err| {
            AgentEnd::NotStarted(format!("cannot create {}: {err}", folder.display()))
        })?;
        let mut child = self.spawn(folder).map_err(|err| {
            if err.kind() == io::ErrorKind::NotFound {
                AgentEnd::Missing
            } else {
                AgentEnd::NotStarted(err.to_string())
            }
        })?;
        let pid = i32::try_from(child.id()).unwrap_or(i32::MAX);
        self.groups.add_tree(pid);
        let (Some(mut stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            kill_group(pid);
            self.groups.remove(pid);
            return Err(AgentEnd::NotStarted("it has no pipes".to_owned()));
        };
        let tail = Tail::default();
        let mut errors = BufReader::new(stderr).split(b'\n');
        let over = self
            .talk(&mut stdin, stdout)
            .or(async {
                self.closed.recv().await.ok();
                Over::Closed
            })
            .or(async {
                read_errors(&mut errors, &tail).await;
                future::pending().await
            })
            .await;
        let mut left = processes::below(pid);
        drop(stdin);
        let status = match over {
            Over::Answered | Over::Silent => within(EXIT_WAIT, child.status()).await,
            _ => None,
        };
        left.extend(processes::below(pid));
        kill_group(pid);
        left.into_iter().for_each(processes::Process::kill);
        self.groups.remove(pid);
        if status.is_none() {
            child.status().await.ok();
        }
        within(STDERR_WAIT, read_errors(&mut errors, &tail)).await;
        let reason = match over {
            Over::Answered | Over::Closed => return Ok(()),
            Over::Late(wait) => format!("it did not answer within {} s", wait.as_secs()),
            Over::Write(err) => format!("cannot write to it: {err}"),
            Over::Silent => match status {
                Some(Ok(status)) => status.to_string(),
                _ => "it said nothing more".to_owned(),
            },
        };
        Err(AgentEnd::Ended {
            reason,
            stderr: tail.lines(),
        })
    }

    fn spawn(&self, folder: &PathBuf) -> io::Result<Child> {
        #[expect(
            clippy::disallowed_methods,
            reason = "the agent with fixed arguments; what is said to it goes through stdin"
        )]
        let mut command = std::process::Command::new(&self.program);
        command.args(ARGS).args(ONLY_ASKED);
        self.folders.set(&mut command, self.account.as_deref());
        command.current_dir(folder).process_group(0);
        smol::process::Command::from(command)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    }

    async fn talk(&self, stdin: &mut ChildStdin, mut stdout: ChildStdout) -> Over {
        for message in self.first.iter().chain(&self.last) {
            if let Err(err) = write(stdin, message).await {
                return Over::Write(err);
            }
        }
        let mut reader = Reader::new();
        let mut answers = 0;
        let first = (self.first.len(), FIRST_WAIT);
        let last = self.last.as_ref();
        let last = last.map(|_| (self.first.len() + 1, LAST_WAIT));
        for (wanted, wait) in std::iter::once(first).chain(last) {
            let read = self.read(&mut stdout, &mut reader, &mut answers, wanted);
            match within(wait, read).await {
                Some(true) => {}
                Some(false) => return Over::Silent,
                None => return Over::Late(wait),
            }
        }
        Over::Answered
    }

    /// Hands on what the agent says until it gave `wanted` answers; false
    /// when its stdout ended before.
    async fn read(
        &self,
        stdout: &mut ChildStdout,
        reader: &mut Reader,
        answers: &mut usize,
        wanted: usize,
    ) -> bool {
        let mut buffer = vec![0; READ_CHUNK];
        while *answers < wanted {
            let n = stdout.read(&mut buffer).await.unwrap_or(0);
            let events: Vec<Event> = if n == 0 {
                reader.finish()
            } else {
                reader.feed(&buffer[..n])
            }
            .into_iter()
            .filter(|event| matches!(event, Event::Usage { .. } | Event::Login { .. }))
            .collect();
            *answers += events.len();
            if !events.is_empty() {
                self.events.deliver(T::from(AgentDone::UsageEvents {
                    ask: self.ask,
                    events,
                }));
            }
            if n == 0 {
                return *answers >= wanted;
            }
        }
        true
    }
}
