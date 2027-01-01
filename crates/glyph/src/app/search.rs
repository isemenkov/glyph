use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use glyph_editor::{Editor, PickerId, SearchRequest};
use log::{debug, warn};

use super::ssh::Route;
use super::{Ctx, Then};
use crate::activity::Shown;
use crate::files::walk::{FILE_CAP, Listed, RankDone, RankJob, Walk};
use crate::find::{FindDone, FindJob, Latest, PromptDone, PromptJob};
use crate::grep::{GrepJob, Grepped};
use crate::outcome::{Outcome, SearchOutcome};
use crate::profile::JobKind;
use crate::words::{Indexes, WordsDone, WordsJob};

/// The searches, word indexes and rankings running, and the file
/// listings and grep searches by picker and the searches of `/` and `?`
/// prompts by generation, with what stops each.
#[derive(Debug, Default)]
pub(super) struct SearchDomain {
    finder: Latest<FindJob>,
    pub(super) prompts: BTreeMap<u64, Arc<AtomicBool>>,
    indexes: Indexes,
    ranker: Latest<RankJob>,
    pub(super) walks: BTreeMap<PickerId, Arc<AtomicBool>>,
    pub(super) greps: BTreeMap<PickerId, (u64, Arc<AtomicBool>)>,
}

impl SearchDomain {
    /// Stops the file listings and grep searches whose picker is gone, and
    /// the prompt searches whose pattern changed or whose prompt closed.
    pub(super) fn stop_closed(&mut self, editor: &Editor) {
        let asked = editor.prompt_searches();
        self.prompts.retain(|generation, stop| {
            let wanted = asked.contains(generation);
            if !wanted {
                stop.store(true, Ordering::Relaxed);
            }
            wanted
        });
        let listing = editor.listing_ids();
        self.walks.retain(|picker, stop| {
            let wanted = listing.contains(picker);
            if !wanted {
                stop.store(true, Ordering::Relaxed);
            }
            wanted
        });
        let open = editor.overlay_ids();
        self.greps.retain(|picker, (_, stop)| {
            let wanted = open.contains(picker);
            if !wanted {
                stop.store(true, Ordering::Relaxed);
            }
            wanted
        });
    }

    pub(super) fn request(&mut self, ctx: &mut Ctx<'_>, request: SearchRequest) {
        match request {
            SearchRequest::FindAll {
                document,
                version,
                generation,
                pattern,
                text,
            } => {
                let job = FindJob {
                    document,
                    version,
                    generation,
                    pattern,
                    text,
                };
                if let Some(job) = self.finder.request(job) {
                    self.start_find(ctx, job);
                }
            }
            SearchRequest::FindPrompt {
                generation,
                pattern,
                text,
                from,
                backward,
                bound,
            } => self.start_prompt(
                ctx,
                PromptJob {
                    generation,
                    pattern,
                    text,
                    from,
                    backward,
                    bound,
                },
            ),
            SearchRequest::IndexWords {
                document,
                version,
                text,
            } => {
                let job = WordsJob {
                    document,
                    version,
                    text,
                };
                if let Some(job) = self.indexes.request(job) {
                    self.start_words(ctx, job);
                }
            }
            SearchRequest::ListFiles { picker, root } => self.start_walk(ctx, picker, root),
            SearchRequest::CancelGrep { picker } => {
                if let Some((_, stop)) = self.greps.remove(&picker) {
                    stop.store(true, Ordering::Relaxed);
                }
            }
            SearchRequest::Grep {
                picker,
                search,
                root,
                pattern,
                options,
                documents,
            } => self.start_grep(
                ctx,
                GrepJob::new(picker, search, root, pattern, options, documents),
            ),
            SearchRequest::RankPicker {
                picker,
                generation,
                query,
                kind,
                items,
                narrow,
            } => {
                let job = RankJob {
                    picker,
                    generation,
                    query,
                    kind,
                    items,
                    narrow,
                };
                if let Some(job) = self.ranker.request(job) {
                    self.start_rank(ctx, job);
                }
            }
        }
    }

    pub(super) fn finished(&mut self, ctx: &mut Ctx<'_>, outcome: SearchOutcome) {
        match outcome {
            SearchOutcome::Found(done) => self.found(ctx, done),
            SearchOutcome::PromptFound(done) => self.prompt_found(ctx, done),
            SearchOutcome::Words(done) => self.words_indexed(ctx, done),
            SearchOutcome::Listed(listed) => self.listed(ctx, listed),
            SearchOutcome::Grepped(done) => self.grepped(ctx, done),
            SearchOutcome::Ranked(done) => self.ranked(ctx, done),
        }
    }

    /// Hands search hits to the editor and starts the waiting search.
    fn found(&mut self, ctx: &mut Ctx<'_>, done: FindDone) {
        match done.result {
            Ok((ranges, capped)) => {
                let taken = ctx.editor.search_result(
                    done.document,
                    done.version,
                    done.generation,
                    ranges,
                    capped,
                );
                if taken {
                    ctx.then(Then::Redraw);
                }
            }
            Err(message) => debug!("search hits: {message}"),
        }
        if let Some(next) = self.finder.finished() {
            self.start_find(ctx, next);
        }
    }

    /// Hands the match of a search prompt to the editor.
    fn prompt_found(&mut self, ctx: &mut Ctx<'_>, done: PromptDone) {
        self.prompts.remove(&done.generation);
        match done.result {
            Ok(found) => {
                if ctx.editor.prompt_result(done.generation, found) {
                    ctx.then(Then::Redraw);
                }
            }
            Err(message) => debug!("prompt search: {message}"),
        }
    }

    /// Hands a document's words to the editor and starts the next index.
    fn words_indexed(&mut self, ctx: &mut Ctx<'_>, done: WordsDone) {
        match done.result {
            Ok(set) => {
                let freed = ctx.editor.words_result(done.document, done.version, set);
                ctx.then(Then::FreeWords(freed));
            }
            Err(message) => debug!("word index: {message}"),
        }
        if let Some(next) = self.indexes.finished() {
            self.start_words(ctx, next);
        }
    }

    /// Hands listed files to the picker, then stops the walk if its
    /// picker is gone.
    fn listed(&mut self, ctx: &mut Ctx<'_>, listed: Listed) {
        let taken = match listed {
            Listed::Batch { picker, labels } => ctx.editor.picker_items(picker, labels, false),
            Listed::Done {
                picker,
                labels,
                capped,
            } => {
                self.walks.remove(&picker);
                let taken = ctx.editor.picker_items(picker, labels, true);
                if taken && capped {
                    ctx.editor
                        .set_message(format!("listed the first {FILE_CAP} files"));
                }
                taken
            }
            Listed::Failed { picker, message } => {
                warn!("cannot list files: {message}");
                self.walks.remove(&picker);
                ctx.editor.picker_error(picker, &message)
            }
        };
        if taken {
            ctx.then(Then::Requests);
            ctx.then(Then::Redraw);
        }
        ctx.then(Then::StopClosed);
    }

    /// Hands grep matches to the picker.
    pub(super) fn grepped(&mut self, ctx: &mut Ctx<'_>, done: Grepped) {
        if let glyph_editor::GrepAnswer::Matches { done: true, .. }
        | glyph_editor::GrepAnswer::Failed(_) = &done.answer
            && self
                .greps
                .get(&done.picker)
                .is_some_and(|(search, _)| *search == done.search)
        {
            self.greps.remove(&done.picker);
        }
        if ctx
            .editor
            .grep_result(done.picker, done.search, done.answer)
        {
            ctx.then(Then::Requests);
            ctx.then(Then::Redraw);
        }
    }

    /// Hands a ranking to the picker and starts the waiting one.
    fn ranked(&mut self, ctx: &mut Ctx<'_>, done: RankDone) {
        if let Some(ranked) = done.ranked
            && ctx
                .editor
                .picker_ranked(done.picker, done.generation, ranked)
        {
            ctx.then(Then::Redraw);
        }
        if let Some(next) = self.ranker.finished() {
            self.start_rank(ctx, next);
        }
    }

    /// Finds the hits of a search on a worker; one that cannot start lets
    /// the waiting one try.
    fn start_find(&mut self, ctx: &mut Ctx<'_>, job: FindJob) {
        let mut next = Some(job);
        while let Some(job) = next.take() {
            let panicked = job.clone();
            let started = ctx.workers.blocking(
                move || Outcome::Search(SearchOutcome::Found(job.run())),
                move |message| Outcome::Search(SearchOutcome::Found(panicked.done(Err(message)))),
            );
            match started {
                Ok(()) => return,
                Err(message) => {
                    warn!("{message}");
                    next = self.finder.finished();
                }
            }
        }
    }

    /// Finds the match of a search prompt on a worker. The one before it is
    /// stopped by `stop_closed` and ends on its own.
    fn start_prompt(&mut self, ctx: &mut Ctx<'_>, job: PromptJob) {
        let generation = job.generation;
        let stop = Arc::new(AtomicBool::new(false));
        self.prompts.insert(generation, Arc::clone(&stop));
        let started = ctx.workers.blocking(
            move || Outcome::Search(SearchOutcome::PromptFound(job.run(&stop))),
            move |message| {
                Outcome::Search(SearchOutcome::PromptFound(PromptDone {
                    generation,
                    result: Err(message),
                }))
            },
        );
        if let Err(message) = started {
            warn!("{message}");
            self.prompts.remove(&generation);
        }
    }

    /// Indexes a document's words on a worker; one that cannot start
    /// lets the next waiting one try.
    fn start_words(&mut self, ctx: &mut Ctx<'_>, job: WordsJob) {
        let mut next = Some(job);
        while let Some(job) = next.take() {
            let panicked = job.clone();
            let started = ctx.workers.blocking(
                move || Outcome::Search(SearchOutcome::Words(job.run())),
                move |message| Outcome::Search(SearchOutcome::Words(panicked.done(Err(message)))),
            );
            match started {
                Ok(()) => return,
                Err(message) => {
                    warn!("{message}");
                    next = self.indexes.finished();
                }
            }
        }
    }

    /// Lists the files under `root` on a worker, stopping the listing
    /// that runs for the same picker.
    fn start_walk(&mut self, ctx: &mut Ctx<'_>, picker: PickerId, root: PathBuf) {
        let stop = Arc::new(AtomicBool::new(false));
        if let Some(old) = self.walks.insert(picker, Arc::clone(&stop)) {
            old.store(true, Ordering::Relaxed);
        }
        let walk = Walk::new(picker, root);
        let failed = walk.clone();
        let spawner = ctx.workers.spawner();
        let backend = ctx.backend.clone();
        let started = ctx.workers.blocking(
            move || {
                let last = backend.walk(&walk, &stop, |batch| {
                    spawner.deliver(Outcome::Search(SearchOutcome::Listed(batch)));
                });
                Outcome::Search(SearchOutcome::Listed(last))
            },
            move |message| Outcome::Search(SearchOutcome::Listed(failed.failed(message))),
        );
        if let Err(message) = started {
            warn!("{message}");
            self.walks.remove(&picker);
            ctx.editor.picker_error(picker, &message);
        }
    }

    /// Searches on a thread of its own, stopping the search that runs for
    /// the same picker.
    fn start_grep(&mut self, ctx: &mut Ctx<'_>, job: GrepJob) {
        let stop = Arc::new(AtomicBool::new(false));
        let running = (job.search, Arc::clone(&stop));
        if let Some((_, old)) = self.greps.insert(job.picker, running) {
            old.store(true, Ordering::Relaxed);
        }
        let picker = job.picker;
        let failed = job.clone();
        let refused = job.clone();
        let spawner = ctx.workers.spawner();
        let started = ctx.workers.blocking(
            move || {
                let last = job.run(&stop, |batch| {
                    spawner.deliver(Outcome::Search(SearchOutcome::Grepped(batch)));
                });
                Outcome::Search(SearchOutcome::Grepped(last))
            },
            move |message| Outcome::Search(SearchOutcome::Grepped(failed.failed(message))),
        );
        if let Err(message) = started {
            warn!("{message}");
            self.greps.remove(&picker);
            self.grepped(ctx, refused.failed(message));
        }
    }

    /// Ranks on a worker; one that cannot start lets the waiting one try.
    fn start_rank(&mut self, ctx: &mut Ctx<'_>, job: RankJob) {
        let mut next = Some(job);
        while let Some(job) = next.take() {
            let panicked = job.clone();
            let started = ctx.workers.blocking(
                move || Outcome::Search(SearchOutcome::Ranked(job.run())),
                move |_| Outcome::Search(SearchOutcome::Ranked(panicked.done(None))),
            );
            match started {
                Ok(()) => return,
                Err(message) => {
                    warn!("{message}");
                    next = self.ranker.finished();
                }
            }
        }
    }
}

pub(super) const fn job_kind(outcome: &SearchOutcome) -> JobKind {
    match outcome {
        SearchOutcome::Found(_) | SearchOutcome::PromptFound(_) => JobKind::Find,
        SearchOutcome::Words(_) => JobKind::Words,
        SearchOutcome::Listed(_) => JobKind::ListFiles,
        SearchOutcome::Grepped(_) => JobKind::Grep,
        SearchOutcome::Ranked(_) => JobKind::Rank,
    }
}

pub(crate) fn shown(request: &SearchRequest) -> Shown {
    match request {
        SearchRequest::ListFiles { .. } | SearchRequest::Grep { .. } => Shown::Rows,
        SearchRequest::FindAll { .. }
        | SearchRequest::FindPrompt { .. }
        | SearchRequest::IndexWords { .. }
        | SearchRequest::CancelGrep { .. }
        | SearchRequest::RankPicker { .. } => Shown::Nothing,
    }
}

pub(super) const fn route(request: &SearchRequest) -> Route {
    match request {
        SearchRequest::ListFiles { .. } => Route::Placed,
        SearchRequest::FindAll { .. }
        | SearchRequest::FindPrompt { .. }
        | SearchRequest::IndexWords { .. }
        | SearchRequest::RankPicker { .. }
        | SearchRequest::CancelGrep { .. } => Route::Here,
        SearchRequest::Grep { .. } => Route::Refused("project search is not available over ssh"),
    }
}
