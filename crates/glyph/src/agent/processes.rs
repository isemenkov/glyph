//! The processes an agent started. It runs commands in process groups of
//! their own, so killing its group leaves them.

use std::collections::BTreeMap;
use std::fs;

use rustix::process::{Pid, Signal, kill_process};

/// A process, with its start time, as its id may go to another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Process {
    pid: i32,
    started: u64,
}

impl Process {
    pub(super) fn is_alive(self) -> bool {
        stat(self.pid).is_some_and(|stat| stat.started == self.started && !stat.dead)
    }

    pub(super) fn kill(self) {
        if self.is_alive()
            && let Some(pid) = Pid::from_raw(self.pid)
        {
            kill_process(pid, Signal::KILL).ok();
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Stat {
    parent: i32,
    group: i32,
    started: u64,
    /// Ended, its parent not told yet.
    dead: bool,
}

/// The processes below `root`, without it. One whose parent ended is not
/// found: it belongs to another process then.
pub(super) fn below(root: i32) -> Vec<Process> {
    let mut children: BTreeMap<i32, Vec<Process>> = BTreeMap::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    for pid in entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
    {
        if let Some(stat) = stat(pid) {
            children.entry(stat.parent).or_default().push(Process {
                pid,
                started: stat.started,
            });
        }
    }
    let mut found = children.remove(&root).unwrap_or_default();
    let mut next = 0;
    while let Some(process) = found.get(next) {
        found.extend(children.remove(&process.pid).unwrap_or_default());
        next += 1;
    }
    found
}

/// Kills what runs below `root`.
pub(crate) fn kill_below(root: i32) {
    below(root).into_iter().for_each(Process::kill);
}

/// What started the process `pid`, or the first one of its group, which may
/// be a script around it; `None` unless it runs and began at `started`.
pub(super) fn starter(pid: i32, started: u64) -> Option<i32> {
    let own = stat(pid).filter(|stat| stat.started == started && !stat.dead)?;
    Some(stat(own.group).map_or(own.parent, |first| first.parent))
}

fn stat(pid: i32) -> Option<Stat> {
    parse(&fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

/// Of the fields after the name, which may hold spaces and brackets: the
/// state, the parent, the group and, as the twentieth, the start time.
fn parse(line: &str) -> Option<Stat> {
    let mut fields = line.rsplit_once(')')?.1.split_ascii_whitespace();
    let dead = matches!(fields.next()?, "Z" | "X");
    let parent = fields.next()?.parse().ok()?;
    let group = fields.next()?.parse().ok()?;
    let started = fields.nth(16)?.parse().ok()?;
    Some(Stat {
        parent,
        group,
        started,
        dead,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_read_past_the_name() {
        let line = "42 (a) b) S 7 42 42 0 -1 4194304 1 2 3 4 5 6 7 8 20 0 1 0 9001 100 5";
        assert_eq!(
            parse(line),
            Some(Stat {
                parent: 7,
                group: 42,
                started: 9001,
                dead: false
            })
        );
        assert_eq!(parse("42 (a) S 7"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn this_process_is_alive_only_with_its_start_time() {
        let pid = i32::try_from(std::process::id()).unwrap_or_default();
        let started = stat(pid).map_or(0, |stat| stat.started);
        assert!(Process { pid, started }.is_alive());
        assert!(starter(pid, started).is_some());
        assert_eq!(starter(pid, started + 1), None);
        let other = started + 1;
        assert!(
            !Process {
                pid,
                started: other
            }
            .is_alive()
        );
    }
}
