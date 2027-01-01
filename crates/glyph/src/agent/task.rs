use std::ffi::OsString;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::pin::pin;
use std::process::{ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use glyph_agent::{Event, Reader, Rule};
use glyph_editor::AgentEnd;
use log::debug;
use smol::channel::{self, Receiver, Sender};
use smol::future::{self, FutureExt};
use smol::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use smol::process::{Child, ChildStderr, ChildStdin, ChildStdout};

use super::accounts::{self, ConfigFolders};
use super::{AgentDone, processes};
use crate::lsp::{Groups, Tail, kill_group};
use crate::workers::Spawner;

pub(super) const ARGS: [&str; 11] = [
    "-p",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--include-partial-messages",
    "--permission-prompt-tool",
    "stdio",
    "--permission-mode",
    "manual",
];

/// How long the agent gets to stop its turn, and then to end after its
/// stdin closed.
const PATIENCE: Duration = Duration::from_secs(2);
/// How long an agent that closed its stdout gets to end.
pub(super) const EXIT_WAIT: Duration = Duration::from_secs(1);
/// How long the rest of its stderr is waited for after it ended.
pub(super) const STDERR_WAIT: Duration = Duration::from_millis(200);
pub(super) const READ_CHUNK: usize = 64 * 1024;
/// Has Claude Code report the changes commands make to files. It is not
/// documented; without it the messages only lack them.
const REPORTS_CHANGES: (&str, &str) = ("CLAUDE_CODE_BASH_EDIT_DIFF", "1");
const LAST_STOP: &str = "glyph-end";

/// What is said to an agent.
pub(super) struct Message {
    pub(super) bytes: Vec<u8>,
    /// A turn may be under way from it on.
    pub(super) works: bool,
}

/// One agent process and its pipes, run on the workers.
pub(super) struct Task<T> {
    pub(super) conversation: u64,
    pub(super) program: PathBuf,
    pub(super) root: PathBuf,
    /// The conversation to go on with.
    pub(super) session: Option<String>,
    /// The config folder of its account; `None` leaves the environment as
    /// it is.
    pub(super) account: Option<PathBuf>,
    pub(super) folders: ConfigFolders,
    /// What the agent may do without asking, as told in the conversation.
    pub(super) rules: Vec<Rule>,
    /// Tells it from earlier processes of its conversation.
    pub(super) run: u64,
    pub(super) messages: Receiver<Message>,
    /// Closes when the agent is to end.
    pub(super) closed: Receiver<()>,
    pub(super) events: Spawner<T>,
    pub(super) groups: Groups,
    /// Dropped once nothing of the agent is left.
    pub(super) _left: Sender<()>,
}

/// Why the conversation with the process is over.
enum Over {
    Closed,
    /// Its stdout ended.
    Silent,
    Write(io::Error),
}

impl<T: From<AgentDone> + Send + 'static> Task<T> {
    pub(super) async fn run(self) -> T {
        let end = self.serve().await;
        T::from(AgentDone::Ended {
            conversation: self.conversation,
            run: self.run,
            end,
        })
    }

    async fn serve(&self) -> AgentEnd {
        if let Some(folder) = &self.account
            && let Err(why) = accounts::is_there(folder)
        {
            return AgentEnd::NotStarted(why);
        }
        let mut child = match self.spawn() {
            Ok(child) => child,
            Err(err) if err.kind() == io::ErrorKind::NotFound && self.root.is_dir() => {
                return AgentEnd::Missing;
            }
            Err(err) => return AgentEnd::NotStarted(err.to_string()),
        };
        let pid = i32::try_from(child.id()).unwrap_or(i32::MAX);
        self.groups.add_tree(pid);
        let (Some(mut stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            kill_group(pid);
            self.groups.remove(pid);
            return AgentEnd::NotStarted("it has no pipes".to_owned());
        };
        let working = AtomicBool::new(false);
        let (turn_ended, turns) = channel::bounded::<()>(1);
        let (output, silent) = channel::bounded::<()>(1);
        let tail = Tail::default();
        let mut errors = BufReader::new(stderr).split(b'\n');
        let mut left = Vec::new();
        let (over, status) = {
            let mut io = pin!(async {
                let said = async {
                    self.read(stdout, &working, &turn_ended).await;
                    drop(output);
                };
                future::zip(said, read_errors(&mut errors, &tail)).await;
                future::pending::<()>().await;
            });
            let talk = async {
                let over = self
                    .talk(&mut stdin, &working)
                    .or(async {
                        self.closed.recv().await.ok();
                        Over::Closed
                    })
                    .or(async {
                        silent.recv().await.ok();
                        Over::Silent
                    })
                    .await;
                let patience = if matches!(over, Over::Closed) {
                    if working.load(Ordering::Acquire) {
                        within(PATIENCE, stop_turn(&mut stdin, &turns)).await;
                    }
                    PATIENCE
                } else {
                    EXIT_WAIT
                };
                left = processes::below(pid);
                drop(stdin);
                (over, within(patience, child.status()).await)
            };
            let unread = async {
                io.as_mut().await;
                future::pending().await
            };
            talk.or(unread).await
        };
        left.extend(processes::below(pid));
        kill_group(pid);
        left.into_iter().for_each(processes::Process::kill);
        self.groups.remove(pid);
        if status.is_none() {
            child.status().await.ok();
        }
        within(STDERR_WAIT, read_errors(&mut errors, &tail)).await;
        AgentEnd::Ended {
            reason: reason(&over, status),
            stderr: tail.lines(),
        }
    }

    fn spawn(&self) -> io::Result<Child> {
        #[expect(
            clippy::disallowed_methods,
            reason = "the agent with fixed arguments; what is said to it goes through stdin"
        )]
        let mut command = std::process::Command::new(&self.program);
        command.args(ARGS);
        if let Some(session) = &self.session {
            command.args(["--resume", session]);
        }
        if let Some(allowed) = glyph_agent::allowed_tools(&self.rules) {
            command.arg(format!("--allowedTools={allowed}"));
        }
        self.folders.set(&mut command, self.account.as_deref());
        command.envs(reports_changes(|name| std::env::var_os(name)));
        command.current_dir(&self.root).process_group(0);
        smol::process::Command::from(command)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    }

    /// Hands the messages to the agent until a write fails.
    async fn talk(&self, stdin: &mut ChildStdin, working: &AtomicBool) -> Over {
        while let Ok(message) = self.messages.recv().await {
            if message.works {
                working.store(true, Ordering::Release);
            }
            if let Err(err) = write(stdin, &message.bytes).await {
                return Over::Write(err);
            }
        }
        Over::Closed
    }

    /// Hands on what the agent says until its stdout ends.
    async fn read(&self, mut stdout: ChildStdout, working: &AtomicBool, turn_ended: &Sender<()>) {
        let mut reader = Reader::new();
        let mut buffer = vec![0; READ_CHUNK];
        loop {
            let n = stdout.read(&mut buffer).await.unwrap_or(0);
            let events = if n == 0 {
                reader.finish()
            } else {
                reader.feed(&buffer[..n])
            };
            for event in &events {
                match event {
                    Event::End(_) => {
                        working.store(false, Ordering::Release);
                        turn_ended.try_send(()).ok();
                    }
                    Event::Unknown { kind, .. } => {
                        debug!(target: "glyph::agent", "unknown message: {kind}");
                    }
                    Event::Malformed { reason, .. } => {
                        debug!(target: "glyph::agent", "unreadable message: {reason}");
                    }
                    _ => {}
                }
            }
            if !events.is_empty() {
                self.events.deliver(T::from(AgentDone::Events {
                    conversation: self.conversation,
                    run: self.run,
                    events,
                }));
            }
            if n == 0 {
                return;
            }
        }
    }
}

/// The variable to set for the reports; a user who set it decides.
fn reports_changes(env: impl Fn(&str) -> Option<OsString>) -> Option<(&'static str, &'static str)> {
    Some(REPORTS_CHANGES).filter(|(name, _)| env(name).is_none())
}

pub(super) async fn write(stdin: &mut ChildStdin, message: &[u8]) -> io::Result<()> {
    stdin.write_all(message).await?;
    stdin.flush().await
}

/// Interrupts the turn under way and waits for its end.
async fn stop_turn(stdin: &mut ChildStdin, turns: &Receiver<()>) {
    turns.try_recv().ok();
    if write(stdin, &glyph_agent::interrupt(LAST_STOP))
        .await
        .is_ok()
    {
        turns.recv().await.ok();
    }
}

/// `None` when `future` takes longer.
pub(super) async fn within<R>(time: Duration, future: impl Future<Output = R>) -> Option<R> {
    async { Some(future.await) }
        .or(async {
            smol::Timer::after(time).await;
            None
        })
        .await
}

pub(super) async fn read_errors(errors: &mut smol::io::Split<BufReader<ChildStderr>>, tail: &Tail) {
    while let Some(Ok(line)) = smol::stream::StreamExt::next(errors).await {
        let line = String::from_utf8_lossy(&line);
        let line = line.trim_end_matches('\r');
        debug!(target: "glyph::agent", "{line}");
        tail.push(line);
    }
}

fn reason(over: &Over, status: Option<io::Result<ExitStatus>>) -> String {
    let status = match status {
        Some(Ok(status)) => status.to_string(),
        Some(Err(err)) => err.to_string(),
        None => "it did not exit".to_owned(),
    };
    match over {
        Over::Write(err) if err.kind() != io::ErrorKind::BrokenPipe => {
            format!("cannot write to it: {err}; {status}")
        }
        _ => status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_are_asked_for_unless_the_environment_says() {
        assert_eq!(reports_changes(|_| None), Some(REPORTS_CHANGES));
        for value in ["0", "", "1"] {
            let env = |name: &str| (name == REPORTS_CHANGES.0).then(|| OsString::from(value));
            assert_eq!(reports_changes(env), None, "{value:?}");
        }
    }
}
