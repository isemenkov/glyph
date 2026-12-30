use glyph_editor::{ChangesBase, DocumentId, SyntaxRequest};
use log::warn;

use super::ssh::Route;
use super::{Ctx, Then};
use crate::activity::Shown;
use crate::outcome::{Outcome, SyntaxOutcome};
use crate::parse::{ParseDone, ParseJob, Parses};
use crate::profile::JobKind;

/// The parses running and waiting.
#[derive(Debug, Default)]
pub(super) struct SyntaxDomain {
    parses: Parses,
}

impl SyntaxDomain {
    pub(super) fn request(&mut self, ctx: &mut Ctx<'_>, request: SyntaxRequest) {
        match request {
            request @ (SyntaxRequest::Parse { .. } | SyntaxRequest::ParseBase { .. }) => {
                if let Some(job) = ParseJob::of(request).and_then(|job| self.parses.request(job)) {
                    self.start_parse(ctx, job);
                }
            }
            SyntaxRequest::SyntaxSymbols {
                seq,
                grammar,
                tree,
                text,
                ..
            } => Self::start_outline(ctx, seq, grammar, tree, text),
        }
    }

    pub(super) fn finished(&mut self, ctx: &mut Ctx<'_>, outcome: SyntaxOutcome) {
        match outcome {
            SyntaxOutcome::Parsed(done) => self.parsed(ctx, done),
            SyntaxOutcome::Symbols { seq, symbols } => {
                if ctx.editor.syntax_symbols_result(seq, symbols) {
                    ctx.then(Then::Redraw);
                }
            }
        }
    }

    /// Hands a tree to the editor; the waiting parse of the same document
    /// text starts once the requests are carried out.
    fn parsed(&mut self, ctx: &mut Ctx<'_>, done: ParseDone) {
        let (document, version, changed) = (done.document, done.version, done.changed);
        match (done.tree, done.side) {
            (Ok(tree), Some(side)) => {
                if ctx
                    .editor
                    .base_parse_result(document, side, version, done.grammar, tree)
                {
                    ctx.then(Then::Requests);
                    ctx.then(Then::Redraw);
                }
            }
            (Ok(tree), None) => match ctx.editor.parse_result(document, version, tree, changed) {
                Ok(replaced) => {
                    self.parses.free(replaced);
                    ctx.then(Then::Redraw);
                }
                Err(tree) => self.parses.free(tree),
            },
            (Err(message), Some(side)) => {
                let text = match side {
                    ChangesBase::Head => "HEAD",
                    ChangesBase::Index => "staged",
                    ChangesBase::Review => "reviewed",
                };
                warn!("cannot parse the {text} text of document {document}: {message}");
            }
            (Err(message), None) => warn!("cannot parse document {document}: {message}"),
        }
        ctx.then(Then::NextParse(document, done.side));
    }

    /// After the parse of a document's text, or with `side` of that base
    /// text, finished: starts the waiting one.
    pub(super) fn next_parse(
        &mut self,
        ctx: &mut Ctx<'_>,
        document: DocumentId,
        side: Option<ChangesBase>,
    ) {
        if let Some(next) = self.parses.finished(document, side) {
            self.start_parse(ctx, next);
        }
    }

    /// Frees `values` off the event loop.
    pub(super) fn free(&self, values: impl Send + 'static) {
        self.parses.free(values);
    }

    /// Parses on a worker; one that cannot start lets the waiting one
    /// of the same document text try.
    fn start_parse(&mut self, ctx: &mut Ctx<'_>, job: ParseJob) {
        let mut next = Some(job);
        while let Some(mut job) = next.take() {
            job.names = ctx.editor.language_names().clone();
            let (document, side) = (job.document, job.side);
            let panicked = job.clone();
            let started = ctx.workers.blocking(
                move || Outcome::Syntax(SyntaxOutcome::Parsed(job.run())),
                move |message| Outcome::Syntax(SyntaxOutcome::Parsed(panicked.done(Err(message)))),
            );
            match started {
                Ok(()) => return,
                Err(message) => {
                    warn!("{message}");
                    next = self.parses.finished(document, side);
                }
            }
        }
    }

    /// Outlines a document's tree on a worker.
    fn start_outline(
        ctx: &mut Ctx<'_>,
        seq: u64,
        grammar: glyph_syntax::Grammar,
        tree: glyph_syntax::Tree,
        text: glyph_core::Rope,
    ) {
        let started = ctx.workers.blocking(
            move || {
                Outcome::Syntax(SyntaxOutcome::Symbols {
                    seq,
                    symbols: glyph_syntax::symbols(grammar, &tree, &text),
                })
            },
            move |message| {
                warn!("cannot outline the document: {message}");
                Outcome::Syntax(SyntaxOutcome::Symbols {
                    seq,
                    symbols: Vec::new(),
                })
            },
        );
        if let Err(message) = started {
            warn!("{message}");
        }
    }
}

pub(super) const fn job_kind(outcome: &SyntaxOutcome) -> JobKind {
    match outcome {
        SyntaxOutcome::Parsed(_) => JobKind::Parse,
        SyntaxOutcome::Symbols { .. } => JobKind::Symbols,
    }
}

pub(crate) fn shown(request: &SyntaxRequest) -> Shown {
    match request {
        SyntaxRequest::SyntaxSymbols { .. } => Shown::Rows,
        SyntaxRequest::Parse { .. } | SyntaxRequest::ParseBase { .. } => Shown::Nothing,
    }
}

pub(super) const fn route(request: &SyntaxRequest) -> Route {
    match request {
        SyntaxRequest::Parse { .. }
        | SyntaxRequest::ParseBase { .. }
        | SyntaxRequest::SyntaxSymbols { .. } => Route::Here,
    }
}
