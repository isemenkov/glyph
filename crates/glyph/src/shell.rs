//! Running a shell command once per input, each run in its own process
//! group so that stopping one ends what it started.

use std::cell::Cell;
use std::future::{Future, poll_fn};
use std::io;
use std::num::NonZeroUsize;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::pin::pin;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use glyph_core::Rope;
use glyph_editor::{ShellOutput, cleaned, first_line};
use smol::LocalExecutor;
use smol::future::{poll_once, zip};
use smol::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use smol::lock::Semaphore;

use crate::git::kill;
use crate::lsp::Groups;

/// A run that prints more is killed.
const MAX_OUTPUT: usize = 64 * 1024 * 1024;

/// One command line and what its runs read.
#[derive(Debug)]
pub(crate) struct ShellJob {
    /// The shell and its arguments, before the command line.
    pub(crate) program: Vec<String>,
    pub(crate) line: String,
    /// Glyph's own when empty.
    pub(crate) dir: PathBuf,
    pub(crate) inputs: Vec<Option<Rope>>,
    /// Whether stdout is wanted.
    pub(crate) output: bool,
}

/// Stops a job from another thread.
#[derive(Debug, Clone, Default)]
pub(crate) struct Stop {
    groups: Groups,
    stopped: Arc<AtomicBool>,
}

impl Stop {
    /// Kills what runs; nothing more starts.
    pub(crate) fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.groups.kill_all();
    }

    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }
}

/// A run's process group, listed while it runs.
struct Listed<'a> {
    pid: i32,
    lists: [&'a Groups; 2],
}

impl<'a> Listed<'a> {
    fn new(pid: i32, lists: [&'a Groups; 2]) -> Self {
        for groups in lists {
            groups.add(pid);
        }
        Self { pid, lists }
    }
}

impl Drop for Listed<'_> {
    fn drop(&mut self) {
        for groups in self.lists {
            groups.remove(self.pid);
        }
    }
}

impl ShellJob {
    /// What every run printed, in the order of the inputs. As many run at
    /// once as there are cores; after one fails no more start. `groups`
    /// holds the runs' process groups for a quit or a panic.
    ///
    /// # Errors
    ///
    /// The message of the first run that failed: it ended with an error,
    /// or printed to stderr alone.
    pub(crate) fn run(&self, groups: &Groups, stop: &Stop) -> Result<ShellOutput, String> {
        let at_once = thread::available_parallelism().map_or(1, NonZeroUsize::get);
        let room = Semaphore::new(at_once);
        let over = Cell::new(false);
        let (room, over) = (&room, &over);
        let executor = LocalExecutor::new();
        let runs: Vec<_> = self
            .inputs
            .iter()
            .map(|input| {
                executor.spawn(async move {
                    let _permit = room.acquire().await;
                    if over.get() || stop.is_stopped() {
                        return None;
                    }
                    let printed = self.run_one(input.as_ref(), groups, stop).await;
                    over.set(over.get() || printed.is_err());
                    Some(printed)
                })
            })
            .collect();
        let printed = smol::block_on(executor.run(async {
            let mut printed = Vec::with_capacity(runs.len());
            for run in runs {
                printed.push(run.await);
            }
            printed
        }));
        let mut output = ShellOutput::default();
        for bytes in printed.into_iter().flatten() {
            let text = match String::from_utf8(bytes?) {
                Ok(text) => text,
                Err(err) => {
                    output.lossy = true;
                    String::from_utf8_lossy(err.as_bytes()).into_owned()
                }
            };
            output.texts.push(text);
        }
        if output.texts.len() < self.inputs.len() {
            return Err("stopped".to_owned());
        }
        Ok(output)
    }

    async fn run_one(
        &self,
        input: Option<&Rope>,
        groups: &Groups,
        stop: &Stop,
    ) -> Result<Vec<u8>, String> {
        let Some((program, args)) = self.program.split_first() else {
            return Err("no shell is set".to_owned());
        };
        #[expect(
            clippy::disallowed_methods,
            reason = "the shell set in config.toml, on a line the user typed to be run"
        )]
        let mut command = std::process::Command::new(program);
        command.args(args).arg(&self.line).process_group(0);
        if !self.dir.as_os_str().is_empty() {
            if !self.dir.is_dir() {
                return Err(format!("no directory {}", self.dir.display()));
            }
            command.current_dir(&self.dir);
        }
        let wanted = |on: bool| if on { Stdio::piped() } else { Stdio::null() };
        let mut child = smol::process::Command::from(command)
            .stdin(wanted(input.is_some()))
            .stdout(wanted(self.output))
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| match err.kind() {
                io::ErrorKind::NotFound => format!("{program} not found"),
                _ => format!("{program} failed to start: {err}"),
            })?;
        let pid = i32::try_from(child.id()).unwrap_or(i32::MAX);
        let _listed = Listed::new(pid, [groups, &stop.groups]);
        if stop.is_stopped() {
            kill(pid);
        }
        let stdin = child.stdin.take();
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        let write = async {
            if let (Some(mut stdin), Some(input)) = (stdin, input) {
                for chunk in input.chunks() {
                    if stdin.write_all(chunk.as_bytes()).await.is_err() {
                        break;
                    }
                }
            }
        };
        let (mut printed, mut errors) = (Vec::new(), Vec::new());
        let status = {
            let mut pipes = pin!(zip(
                write,
                zip(
                    read(stdout, &mut printed, pid),
                    read(stderr, &mut errors, pid)
                )
            ));
            let mut exit = pin!(child.status());
            let mut closed = false;
            let status = poll_fn(|cx| {
                closed = closed || pipes.as_mut().poll(cx).is_ready();
                exit.as_mut().poll(cx)
            })
            .await;
            // A program left in the background may hold the pipes open for
            // good, so only what is in them already is still read.
            if !closed {
                poll_once(pipes).await;
            }
            status
        };
        if printed.len().max(errors.len()) > MAX_OUTPUT {
            return Err("the command printed too much".to_owned());
        }
        let status = status.map_err(|err| format!("the command failed: {err}"))?;
        let errors = cleaned(&String::from_utf8_lossy(&errors));
        let first = first_line(&errors);
        if status.success() && (first.is_empty() || !printed.is_empty()) {
            return Ok(printed);
        }
        Err(if first.is_empty() {
            format!("the command failed: {status}")
        } else {
            first.to_owned()
        })
    }
}

/// Reads `pipe` into `out` to its end; past `MAX_OUTPUT` the process
/// group `pid` is killed.
async fn read(pipe: Option<impl AsyncRead + Unpin>, out: &mut Vec<u8>, pid: i32) {
    let Some(pipe) = pipe else {
        return;
    };
    pipe.take(MAX_OUTPUT as u64 + 1).read_to_end(out).await.ok();
    if out.len() > MAX_OUTPUT {
        kill(pid);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::test_dir::TestDir;

    const LIMIT: Duration = Duration::from_secs(10);

    fn job(line: &str, inputs: &[Option<&str>]) -> ShellJob {
        ShellJob {
            program: vec!["sh".to_owned(), "-c".to_owned()],
            line: line.to_owned(),
            dir: std::env::temp_dir(),
            inputs: inputs
                .iter()
                .map(|input| input.map(Rope::from_str))
                .collect(),
            output: true,
        }
    }

    fn run(line: &str, inputs: &[Option<&str>]) -> Result<Vec<String>, String> {
        let groups = Groups::default();
        let stop = Stop::default();
        let output = job(line, inputs).run(&groups, &stop);
        assert_eq!(groups.pids(), Vec::<i32>::new());
        assert_eq!(stop.groups.pids(), Vec::<i32>::new());
        output.map(|output| {
            assert!(!output.lossy);
            output.texts
        })
    }

    fn texts(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|&text| text.to_owned()).collect()
    }

    /// Whether `pid` runs, a zombie not counting.
    fn alive(pid: i32) -> bool {
        std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
            stat.rsplit_once(") ")
                .is_some_and(|(_, rest)| !rest.starts_with('Z'))
        })
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        let deadline = Instant::now() + LIMIT;
        while !done() {
            assert!(Instant::now() < deadline, "{what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// The pid a script wrote to `file` with a line break after it.
    fn written_pid(file: &Path) -> Option<i32> {
        let text = std::fs::read_to_string(file).ok()?;
        text.strip_suffix('\n')?.parse().ok()
    }

    #[test]
    fn each_input_is_run_once_and_answers_in_order() {
        assert_eq!(run("sort", &[Some("c\na\nb\n")]), Ok(texts(&["a\nb\nc\n"])));
        let inputs: Vec<String> = (0..100).map(|n| n.to_string()).collect();
        let given: Vec<Option<&str>> = inputs.iter().map(|text| Some(text.as_str())).collect();
        assert_eq!(run("cat", &given), Ok(inputs));
        assert_eq!(run("echo hi", &[None, None]), Ok(texts(&["hi\n", "hi\n"])));
    }

    #[test]
    fn more_than_a_pipe_holds_goes_through() {
        let big = "0123456789abcdef\n".repeat(100_000);
        assert_eq!(run("cat", &[Some(&big)]), Ok(vec![big.clone()]));
        assert_eq!(run("head -c 3", &[Some(&big)]), Ok(texts(&["012"])));
    }

    #[test]
    fn it_runs_in_the_directory() {
        let mut job = job("pwd", &[None]);
        let dir = std::env::temp_dir();
        let run = |job: &ShellJob| job.run(&Groups::default(), &Stop::default());
        assert_eq!(
            run(&job).map(|output| output.texts),
            Ok(vec![format!("{}\n", dir.display())])
        );
        job.dir = PathBuf::from("/glyph-no-such-dir");
        assert_eq!(run(&job), Err("no directory /glyph-no-such-dir".to_owned()));
        job.dir = PathBuf::new();
        assert!(run(&job).is_ok());
        job.program = vec!["glyph-no-such-shell".to_owned()];
        assert_eq!(run(&job), Err("glyph-no-such-shell not found".to_owned()));
    }

    #[test]
    fn a_failure_gives_the_first_stderr_line() {
        for (line, message) in [
            ("false", "the command failed: exit status: 1"),
            ("echo out; echo >&2; echo ' bad' >&2; exit 2", "bad"),
            ("printf '\\033[31mred\\033[0m\\n' >&2", "red"),
        ] {
            assert_eq!(run(line, &[None]), Err(message.to_owned()), "{line}");
        }
        assert_eq!(
            run(
                "read x; test $x = a || { echo $x >&2; exit 1; }",
                &[Some("a\n"), Some("b\n")]
            ),
            Err("b".to_owned())
        );
        assert_eq!(
            run("echo note >&2; echo out", &[None]),
            Ok(texts(&["out\n"]))
        );
        assert_eq!(run("true", &[None]), Ok(texts(&[""])));
    }

    #[test]
    fn output_that_is_not_utf8_is_marked() {
        let output = job("printf 'a\\377'", &[None]).run(&Groups::default(), &Stop::default());
        assert_eq!(
            output,
            Ok(ShellOutput {
                texts: vec!["a\u{fffd}".to_owned()],
                lossy: true,
            })
        );
    }

    #[test]
    fn unwanted_output_is_dropped() {
        let mut job = job("cat; echo more", &[Some("a")]);
        job.output = false;
        assert_eq!(
            job.run(&Groups::default(), &Stop::default()),
            Ok(ShellOutput {
                texts: vec![String::new()],
                lossy: false,
            })
        );
    }

    #[test]
    fn a_program_left_in_the_background_runs_on_and_is_not_waited_for() {
        let dir = TestDir::new("shell-background");
        let file = dir.path().join("pid");
        let line = format!("sleep 100 & echo $! > '{}'; echo done", file.display());
        let started = Instant::now();
        assert_eq!(run(&line, &[Some("x")]), Ok(texts(&["done\n"])));
        assert!(started.elapsed() < Duration::from_secs(50));
        let pid = written_pid(&file).unwrap_or_else(|| panic!("no pid"));
        assert!(alive(pid));
        if let Some(pid) = rustix::process::Pid::from_raw(pid) {
            rustix::process::kill_process(pid, rustix::process::Signal::KILL).ok();
        }
    }

    #[test]
    fn stopping_kills_what_runs_and_starts_nothing_more() {
        let dir = TestDir::new("shell-stop");
        let file = dir.path().join("pid");
        let line = format!("sleep 100 & echo $! > '{}'; wait", file.display());
        let stop = Stop::default();
        let stopper = stop.clone();
        let handle = thread::spawn(move || job(&line, &[None]).run(&Groups::default(), &stop));
        until("no pid", || written_pid(&file).is_some());
        let pid = written_pid(&file).unwrap_or_default();
        assert!(alive(pid));
        stopper.stop();
        assert!(handle.join().is_ok_and(|result| result.is_err()));
        until("sleep still runs", || !alive(pid));
        assert_eq!(
            job("echo hi", &[None]).run(&Groups::default(), &stopper),
            Err("stopped".to_owned())
        );
    }
}
