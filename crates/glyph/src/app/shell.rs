use std::collections::BTreeMap;
use std::time::Instant;

use glyph_editor::ShellRequest;
use log::warn;

use super::ssh::Route;
use super::{Ctx, Then};
use crate::activity::Shown;
use crate::lsp::Groups;
use crate::outcome::{Outcome, ShellOutcome};
use crate::shell::{ShellJob, Stop};

/// The shell commands running.
#[derive(Debug)]
pub(super) struct ShellDomain {
    groups: Groups,
    pub(super) running: BTreeMap<u64, Stop>,
}

impl ShellDomain {
    pub(super) fn new(groups: &Groups) -> Self {
        Self {
            groups: groups.clone(),
            running: BTreeMap::new(),
        }
    }

    /// `program` is the `shell` setting.
    pub(super) fn request(
        &mut self,
        ctx: &mut Ctx<'_>,
        request: ShellRequest,
        program: Vec<String>,
    ) {
        match request {
            ShellRequest::Run {
                job,
                line,
                dir,
                inputs,
                output,
            } => {
                let shown = ctx.loader.start(running(&line));
                let shell = ShellJob {
                    program,
                    line,
                    dir,
                    inputs,
                    output,
                };
                let stop = Stop::default();
                self.running.insert(job, stop.clone());
                let groups = self.groups.clone();
                let started = ctx.workers.blocking_held(
                    shown,
                    move || {
                        let result = shell.run(&groups, &stop);
                        Outcome::Shell(ShellOutcome { job, result })
                    },
                    move |message| {
                        let result = Err(format!("the command failed: {message}"));
                        Outcome::Shell(ShellOutcome { job, result })
                    },
                );
                if let Err(message) = started {
                    warn!("{message}");
                    let result = Err(message);
                    self.finished(ctx, ShellOutcome { job, result });
                }
            }
            ShellRequest::Stop { jobs } => {
                for job in jobs {
                    if let Some(stop) = self.running.remove(&job) {
                        stop.stop();
                    }
                }
            }
        }
    }

    pub(super) fn finished(&mut self, ctx: &mut Ctx<'_>, outcome: ShellOutcome) {
        self.running.remove(&outcome.job);
        ctx.editor
            .shell_result(outcome.job, outcome.result, Instant::now());
        ctx.then(Then::Requests);
        ctx.then(Then::Redraw);
    }

    /// Stops every command, for the quit.
    pub(super) fn stop_all(&mut self) {
        for stop in std::mem::take(&mut self.running).into_values() {
            stop.stop();
        }
    }
}

fn running(line: &str) -> String {
    format!("running {}", line.trim())
}

pub(crate) fn shown(request: &ShellRequest) -> Shown {
    match request {
        ShellRequest::Run { line, .. } => Shown::Label(running(line)),
        ShellRequest::Stop { .. } => Shown::Nothing,
    }
}

pub(super) const fn route(request: &ShellRequest) -> Route {
    match request {
        ShellRequest::Run { .. } | ShellRequest::Stop { .. } => Route::Here,
    }
}
