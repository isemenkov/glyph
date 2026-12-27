use std::path::PathBuf;
use std::time::Instant;

use glyph_config::keymap;
use glyph_config::{Key, KeyCode, KeySequence};
use glyph_core::{Range, Rope, Selection};
use glyph_editor::{
    BranchOutcome, ChangedFile, Commit, CutKind, DocumentId, Editor, EditorError, FileChange,
    FileSide, FileText, GitRequest, GraphCut, GraphRow, Invocation, KeyPress, Keymap, LOG_NAME,
    LogBatch, LogRow, LogStart, ObjectId, PickerKind, Place, PromptKind, Ref, RefKind, RefsFor,
    RefsMode, RefsState, Repo, Request, RowKind, SharedGraph, SwitchRef,
};
use glyph_git::{Details, Order, RefEntry};

fn on() -> Editor {
    let mut editor = Editor::with_builtin_commands();
    editor.set_directories(PathBuf::from("/r"), PathBuf::from("/r"));
    editor
}

pub(crate) fn repo() -> Repo {
    Repo {
        root: PathBuf::from("/r"),
        git_dir: PathBuf::from("/r/.git"),
        common_dir: PathBuf::from("/r/.git"),
    }
}

pub(crate) fn id(n: usize) -> ObjectId {
    ObjectId::parse(&format!("{n:040x}")).unwrap_or_else(|| panic!("{n}"))
}

/// Commits `n - 1` down to 0, each the parent of the one before.
pub(crate) fn chain(n: usize) -> Vec<Commit> {
    (0..n)
        .rev()
        .map(|k| Commit {
            id: id(k + 1),
            parents: if k == 0 { Vec::new() } else { vec![id(k)] },
            refs: if k + 1 == n {
                vec![Ref {
                    kind: RefKind::Head,
                    name: "main".into(),
                }]
            } else {
                Vec::new()
            },
            author: "Ann".into(),
            time: 0,
            subject: format!("c{k}"),
        })
        .collect()
}

pub(crate) fn run(editor: &mut Editor, name: &str) -> Result<(), EditorError> {
    editor.run(name, Invocation::new(Instant::now()))
}

/// Runs `git_log` and answers its load: the load and its graph.
pub(crate) fn opened(editor: &mut Editor) -> (u64, SharedGraph) {
    run(editor, "git_log").unwrap_or_else(|err| panic!("{err}"));
    let load = editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Git(GitRequest::LogLoad {
                load,
                start: LogStart::Discover { .. },
                order: Order::Topo,
                scope: None,
                file: None,
                graph,
            }) => Some((load, graph)),
            _ => None,
        });
    load.unwrap_or_else(|| panic!("no load asked"))
}

/// Sends the commits as one batch each, laid out in turn.
pub(crate) struct Feed {
    graph: SharedGraph,
    waiting: Vec<Commit>,
    first: bool,
    refs: RefsState,
}

impl Feed {
    pub(crate) fn new(graph: SharedGraph) -> Self {
        Self {
            graph,
            waiting: Vec::new(),
            first: true,
            refs: RefsState::default(),
        }
    }

    /// The refs the first batch carries.
    pub(crate) fn with_refs(mut self, refs: RefsState) -> Self {
        self.refs = refs;
        self
    }

    pub(crate) fn send(
        &mut self,
        editor: &mut Editor,
        load: u64,
        commits: &[Commit],
        done: bool,
    ) -> bool {
        self.waiting.extend(commits.iter().cloned());
        let laid = {
            let mut graph = self.graph.lock();
            let mut laid = graph.push(commits);
            if done {
                laid.extend(graph.finish());
            }
            laid
        };
        let rows: Vec<LogRow> = laid
            .into_iter()
            .map(|graph| LogRow {
                commit: self.waiting.remove(0),
                file: None,
                graph,
            })
            .collect();
        let first = std::mem::replace(&mut self.first, false);
        editor.git_log_batch(
            load,
            LogBatch {
                repo: first.then(repo),
                refs: first.then(|| self.refs.clone()),
                rows,
                done,
            },
        )
    }
}

fn log_text(editor: &Editor) -> String {
    let doc = editor
        .git_log_document()
        .unwrap_or_else(|| panic!("no log"));
    editor
        .document(doc)
        .map_or_default(|doc| doc.text().to_string())
}

pub(crate) fn cursor_line(editor: &Editor) -> usize {
    let view = editor.focused_view();
    let text = editor.focused_document().text();
    text.char_to_line(view.selection().primary().head)
}

#[test]
fn the_log_is_a_read_only_tab_kept_out_of_sessions_and_saves() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    assert_eq!(editor.git_log_document(), None);
    let mut feed = Feed::new(graph);
    assert!(feed.send(&mut editor, load, &chain(3), true));
    let doc = editor
        .git_log_document()
        .unwrap_or_else(|| panic!("no log"));
    assert_eq!(editor.focused_view().document(), doc);
    let document = editor.document(doc).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(document.name(), LOG_NAME);
    assert!(document.is_generated() && !document.is_modified());
    assert_eq!(document.path(), None);
    assert_eq!(log_text(&editor).lines().count(), 3);
    assert!(log_text(&editor).starts_with("main c2"));
    assert!(editor.tabs().contains(&doc));
    assert!(matches!(
        run(&mut editor, "delete_selection"),
        Err(EditorError::ReadOnly(_))
    ));
    assert!(matches!(
        editor.run_typed("w", Instant::now()),
        Err(EditorError::ReadOnly(_))
    ));
    assert!(editor.session().is_none(), "no view on a file is kept");
    assert_eq!(editor.modified_documents(), []);
    let scratch = editor.open_document(Rope::from("x"), None);
    editor
        .show_document(scratch)
        .unwrap_or_else(|err| panic!("{err}"));
    assert!(editor.document(doc).is_ok(), "the log stays open when left");
    assert!(editor.tabs().contains(&doc));
    run(&mut editor, "git_log").unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.focused_view().document(), doc);
    assert!(
        !editor
            .take_requests()
            .iter()
            .any(|request| matches!(request, Request::Git(GitRequest::LogLoad { .. }))),
        "an open log is shown, not loaded again"
    );
}

#[test]
fn closing_the_log_stops_its_load() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(3), false);
    editor.take_requests();
    run(&mut editor, "buffer_close").unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.git_log_document(), None);
    assert!(
        editor
            .take_requests()
            .contains(&Request::Git(GitRequest::LogStop { load }))
    );
}

#[test]
fn appending_a_batch_keeps_the_cursor_and_more_is_asked_near_the_end() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    let commits = chain(8);
    let mut feed = Feed::new(graph);
    feed.send(&mut editor, load, &commits[..4], false);
    let more = |editor: &mut Editor| {
        editor
            .take_requests()
            .contains(&Request::Git(GitRequest::LogMore { load }))
    };
    assert!(more(&mut editor), "the view is within the ahead rows");
    assert!(!more(&mut editor), "asked once until it comes");
    let text = editor.focused_document().text().clone();
    let pos = text.line_to_char(1) + 2;
    let view = editor.focused();
    editor
        .set_selection(view, Selection::point(pos))
        .unwrap_or_else(|err| panic!("{err}"));
    feed.send(&mut editor, load, &commits[4..], true);
    assert_eq!(
        editor.focused_view().selection().primary(),
        Range::point(pos)
    );
    assert_eq!(log_text(&editor).lines().count(), 8);
    assert!(!more(&mut editor), "the log ended");
}

#[test]
fn an_answer_of_an_older_load_is_dropped() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(2), true);
    assert!(!editor.git_log_batch(load + 7, LogBatch::default()));
}

#[test]
fn copy_hash_copies_the_commit_of_each_cursor() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(3), true);
    let text = editor.focused_document().text().clone();
    let view = editor.focused();
    let selection = Selection::new(
        vec![
            Range::point(text.line_to_char(0)),
            Range::point(text.line_to_char(2) + 3),
        ],
        0,
    )
    .unwrap_or_else(|err| panic!("{err}"));
    editor
        .set_selection(view, selection)
        .unwrap_or_else(|err| panic!("{err}"));
    run(&mut editor, "git_log_copy_hash").unwrap_or_else(|err| panic!("{err}"));
    let copied: Vec<String> = editor
        .registers()
        .get('+')
        .unwrap_or_default()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(copied, [id(3).to_string(), id(1).to_string()]);
    assert_eq!(editor.message(), Some("copied 2 hashes"));
    let one = Selection::point(text.line_to_char(1));
    editor
        .set_selection(view, one)
        .unwrap_or_else(|err| panic!("{err}"));
    run(&mut editor, "git_log_copy_hash").unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.message(), Some("copied 0000000"));
}

#[test]
fn a_jump_to_a_ref_loads_batches_until_its_commit_comes() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    let commits = chain(9);
    let mut feed = Feed::new(graph);
    feed.send(&mut editor, load, &commits[..3], false);
    editor.take_requests();
    run(&mut editor, "git_log_branches").unwrap_or_else(|err| panic!("{err}"));
    let asked = editor.take_requests().into_iter().any(|request| {
        request
            == Request::Git(GitRequest::LogRefs {
                load,
                repo: repo(),
                purpose: RefsFor::Picker { filter: false },
            })
    });
    assert!(asked);
    let tag = RefEntry {
        kind: RefKind::Tag,
        name: "v1".into(),
        target: id(2),
        current: false,
        track: None,
        date: 0,
    };
    let state = RefsState {
        refs: vec![tag],
        head: Some(id(9)),
    };
    assert!(editor.git_log_refs(load, RefsFor::Picker { filter: false }, Ok(state)));
    assert_eq!(editor.picker().map(glyph_editor::Picker::len), Some(1));
    editor
        .key(
            &KeyPress::new(Key::parse("ret").unwrap_or_else(|err| panic!("{err}"))),
            Instant::now(),
        )
        .unwrap_or_else(|err| panic!("{err}"));
    assert!(editor.picker().is_none());
    assert!(
        !editor
            .take_requests()
            .contains(&Request::Git(GitRequest::LogMore { load })),
        "the batch asked before is still on its way"
    );
    assert!(editor.git_log_jumping());
    assert_eq!(editor.deadline(), None);
    feed.send(&mut editor, load, &commits[3..6], false);
    assert!(
        editor
            .take_requests()
            .contains(&Request::Git(GitRequest::LogMore { load }))
    );
    feed.send(&mut editor, load, &commits[6..], true);
    assert_eq!(cursor_line(&editor), 7);
    assert!(!editor.git_log_jumping());
    assert_eq!(editor.message(), None);
}

#[test]
fn esc_stops_a_jump_waiting_for_its_commit() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    let mut feed = Feed::new(graph);
    feed.send(&mut editor, load, &chain(5)[..2], false);
    run(&mut editor, "git_log_branches").unwrap_or_else(|err| panic!("{err}"));
    let state = RefsState {
        refs: vec![RefEntry {
            kind: RefKind::Local,
            name: "old".into(),
            target: id(1),
            current: false,
            track: None,
            date: 0,
        }],
        head: None,
    };
    editor.git_log_refs(load, RefsFor::Picker { filter: false }, Ok(state));
    let key = |text: &str| KeyPress::new(Key::parse(text).unwrap_or_else(|err| panic!("{err}")));
    editor
        .key(&key("ret"), Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .key(&key("esc"), Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.message(), Some("stopped loading"));
    assert_eq!(editor.deadline(), None);
}

#[test]
fn refresh_reloads_only_when_refs_moved_and_keeps_the_commit() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(4), true);
    let view = editor.focused();
    let text = editor.focused_document().text().clone();
    editor
        .set_selection(view, Selection::point(text.line_to_char(2)))
        .unwrap_or_else(|err| panic!("{err}"));
    editor.take_requests();
    run(&mut editor, "git_log_refresh").unwrap_or_else(|err| panic!("{err}"));
    let refs_asked = |editor: &mut Editor| {
        editor.take_requests().into_iter().any(|request| {
            matches!(
                request,
                Request::Git(GitRequest::LogRefs {
                    purpose: RefsFor::Refresh,
                    ..
                })
            )
        })
    };
    assert!(refs_asked(&mut editor));
    assert!(editor.git_log_refs(load, RefsFor::Refresh, Ok(RefsState::default())));
    assert!(
        !editor
            .take_requests()
            .iter()
            .any(|request| matches!(request, Request::Git(GitRequest::LogLoad { .. }))),
        "nothing moved"
    );
    editor.refresh_git_log();
    assert!(refs_asked(&mut editor));
    let moved = RefsState {
        refs: Vec::new(),
        head: Some(id(5)),
    };
    editor.git_log_refs(load, RefsFor::Refresh, Ok(moved));
    let reload = editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Git(GitRequest::LogLoad {
                load,
                start: LogStart::Repo(_),
                graph,
                ..
            }) => Some((load, graph)),
            _ => None,
        });
    let (load, graph) = reload.unwrap_or_else(|| panic!("no reload"));
    let mut commits = chain(5);
    commits[0].refs.clear();
    Feed::new(graph).send(&mut editor, load, &commits, true);
    assert_eq!(cursor_line(&editor), 3, "still on c1");
}

#[test]
fn the_order_toggles_and_reloads() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(2), true);
    editor.take_requests();
    run(&mut editor, "git_log_order").unwrap_or_else(|err| panic!("{err}"));
    assert!(editor.take_requests().into_iter().any(|request| matches!(
        request,
        Request::Git(GitRequest::LogLoad {
            order: Order::Date,
            ..
        })
    )));
}

#[test]
fn a_failed_first_load_leaves_no_log() {
    let mut editor = on();
    let (load, _) = opened(&mut editor);
    assert!(editor.git_log_failed(load, "not a git repository"));
    assert_eq!(editor.git_log_document(), None);
    assert_eq!(editor.message(), Some("not a git repository"));
    let (again, _) = opened(&mut editor);
    assert!(again > load);
}

#[test]
fn a_wider_view_pads_the_lines_again() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(2), true);
    let view = editor.focused();
    editor
        .set_view_size(view, 10, 80)
        .unwrap_or_else(|err| panic!("{err}"));
    let first = log_text(&editor)
        .lines()
        .next()
        .map(|line| line.chars().count());
    assert_eq!(first, Some(80));
    editor
        .set_view_size(view, 10, 100)
        .unwrap_or_else(|err| panic!("{err}"));
    let first = log_text(&editor)
        .lines()
        .next()
        .map(|line| line.chars().count());
    assert_eq!(first, Some(100));
}

pub(crate) fn keyed(user: &str) -> Editor {
    let mut editor = on();
    let file = keymap::parse(user, std::path::Path::new("/c/keymap.toml"))
        .unwrap_or_else(|err| panic!("{err:?}"));
    let keymap = Keymap::resolve(&keymap::defaults(), &file, editor.registry())
        .unwrap_or_else(|err| panic!("{err:?}"));
    editor.set_keymap(keymap);
    editor
}

pub(crate) fn type_keys(editor: &mut Editor, typed: &str) {
    let sequence = KeySequence::parse(typed).unwrap_or_else(|err| panic!("{err}"));
    for key in sequence.keys() {
        let text = match key.code {
            KeyCode::Char(c) if key.mods.is_empty() => Some(c.to_string()),
            _ => None,
        };
        let press = KeyPress {
            key: *key,
            fallback: None,
            text,
        };
        editor
            .key(&press, Instant::now())
            .unwrap_or_else(|err| panic!("{typed}: {err}"));
    }
}

fn shows_details(editor: &mut Editor) -> bool {
    editor
        .take_requests()
        .iter()
        .any(|request| matches!(request, Request::Git(GitRequest::LogShow { .. })))
}

#[test]
fn the_log_keys_run_there_and_other_keys_reach_the_mode() {
    let mut editor = keyed("");
    editor.open_file(
        PathBuf::from("/r/a.txt"),
        FileText::new(Rope::from_str("text\n")),
        Place::Focused,
    );
    let (load, graph) = opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(3), true);
    editor.take_requests();
    type_keys(&mut editor, "y");
    assert_eq!(editor.message(), Some("copied 0000000"));
    type_keys(&mut editor, "j");
    assert_eq!(cursor_line(&editor), 1);
    type_keys(&mut editor, "ret");
    assert!(shows_details(&mut editor));
    type_keys(&mut editor, "v ret");
    assert!(shows_details(&mut editor));
    type_keys(&mut editor, "esc");
    let log = editor.git_log_document();
    type_keys(&mut editor, "g p");
    assert_ne!(Some(editor.focused_view().document()), log);
    type_keys(&mut editor, "ret");
    assert!(!shows_details(&mut editor));
}

#[test]
fn a_user_log_key_replaces_or_unbinds_the_default() {
    let mut editor = keyed("[git-log]\nret = \"\"\nr = \"git_log_details\"\n");
    let (load, graph) = opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(3), true);
    editor.take_requests();
    type_keys(&mut editor, "ret");
    assert!(!shows_details(&mut editor));
    type_keys(&mut editor, "r");
    assert!(shows_details(&mut editor));
}

#[test]
fn the_palette_shows_log_keys_after_the_others() {
    let mut editor = keyed("[normal]\n\"space g z\" = \"git_log_details\"\n");
    run(&mut editor, "command_palette").unwrap_or_else(|err| panic!("{err}"));
    let keys = editor.picker().and_then(|picker| {
        picker
            .items()
            .iter()
            .find(|item| &*item.cells[0].text == "git_log_details")
            .map(|item| item.cells[1].text.to_string())
    });
    assert_eq!(keys.as_deref(), Some("space g z, ret (git log)"));
}

#[test]
fn the_log_draws_no_code_blocks() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    let mut commits = chain(3);
    for (n, commit) in commits.iter_mut().enumerate().skip(1) {
        commit.subject = format!("  indented {n}");
    }
    let mut feed = Feed::new(graph);
    assert!(feed.send(&mut editor, load, &commits, true));
    let text = log_text(&editor);
    assert!(
        text.lines()
            .nth(1)
            .is_some_and(|line| line.starts_with("  ")),
        "{text}"
    );
    let found = editor.code_blocks(editor.focused(), 0..3);
    assert!(found.blocks.is_empty() && found.cursor.is_none());
}

fn named(kind: RefKind, name: &str) -> Ref {
    Ref {
        kind,
        name: name.into(),
    }
}

/// A keyed editor showing `chain(3)` with `top` the newest row's refs,
/// and its load.
fn switch_log(top: Vec<Ref>) -> (Editor, u64) {
    let mut editor = keyed("");
    let (load, graph) = opened(&mut editor);
    let mut commits = chain(3);
    commits[0].refs = top;
    Feed::new(graph).send(&mut editor, load, &commits, true);
    editor.take_requests();
    (editor, load)
}

fn switch_requests(editor: &mut Editor) -> Vec<Request> {
    editor
        .take_requests()
        .into_iter()
        .filter(|request| {
            matches!(
                request,
                Request::Git(GitRequest::Switch { .. } | GitRequest::SwitchRefs { .. })
            )
        })
        .collect()
}

fn switch(to: SwitchRef) -> Request {
    Request::Git(GitRequest::Switch {
        root: PathBuf::from("/r"),
        to,
        modified: Vec::new(),
    })
}

#[test]
fn switch_goes_to_the_one_ref_on_the_row() {
    let (mut editor, _) = switch_log(vec![
        named(RefKind::Head, "main"),
        named(RefKind::Local, "dev"),
        named(RefKind::Remote, "origin/HEAD"),
    ]);
    type_keys(&mut editor, "c");
    assert_eq!(
        switch_requests(&mut editor),
        [switch(SwitchRef::Ref {
            kind: RefKind::Local,
            name: "dev".into(),
        })]
    );
}

#[test]
fn several_refs_open_a_picker_of_them_alone_that_resumes_over_them() {
    let (mut editor, _) = switch_log(vec![
        named(RefKind::Local, "dev"),
        named(RefKind::Remote, "origin/dev"),
        named(RefKind::Tag, "v1"),
    ]);
    type_keys(&mut editor, "c");
    let kind = PickerKind::Refs {
        mode: RefsMode::Switch {
            root: PathBuf::from("/r"),
            commit: Some(id(3)),
        },
    };
    assert_eq!(
        editor.picker().map(|picker| picker.kind().clone()),
        Some(kind)
    );
    assert_eq!(
        crate::picker::rows(&editor),
        ["branch  dev", "remote  origin/dev", "tag  v1"]
    );
    type_keys(&mut editor, "esc");
    run(&mut editor, "picker_resume").unwrap_or_else(|err| panic!("{err}"));
    let asked = switch_requests(&mut editor);
    let [Request::Git(GitRequest::SwitchRefs { seq, .. })] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    let entry = |kind, name: &str, at: usize, current, date| RefEntry {
        kind,
        name: name.into(),
        target: id(at),
        current,
        track: None,
        date,
    };
    let refs = vec![
        entry(RefKind::Local, "main", 3, true, 9),
        entry(RefKind::Local, "dev", 3, false, 5),
        entry(RefKind::Local, "old", 1, false, 8),
        entry(RefKind::Tag, "v1", 3, false, 7),
    ];
    let root = PathBuf::from("/r");
    assert!(editor.git_switch_refs(*seq, BranchOutcome::Refs { root, refs }));
    assert_eq!(crate::picker::rows(&editor), ["tag  v1", "branch  dev"]);
    type_keys(&mut editor, "ret");
    assert_eq!(
        switch_requests(&mut editor),
        [switch(SwitchRef::Ref {
            kind: RefKind::Local,
            name: "dev".into(),
        })],
        "the resume keeps the row chosen before"
    );
}

#[test]
fn a_row_without_refs_asks_then_detaches_and_the_cursor_stays_on_it() {
    let (mut editor, load) = switch_log(vec![named(RefKind::Head, "main")]);
    type_keys(&mut editor, "j c");
    assert_eq!(
        editor.prompt().map(|prompt| prompt.kind().clone()),
        Some(PromptKind::GitDetach {
            root: PathBuf::from("/r"),
            id: id(2),
        })
    );
    assert_eq!(
        editor.prompt().map(glyph_editor::Prompt::label),
        Some("detach HEAD at 0000000? (y/n)")
    );
    type_keys(&mut editor, "n");
    assert_eq!(editor.prompt(), None);
    assert_eq!(switch_requests(&mut editor), []);
    type_keys(&mut editor, "c y");
    assert_eq!(
        switch_requests(&mut editor),
        [switch(SwitchRef::Commit(id(2)))]
    );
    editor.refresh_git_log();
    editor.take_requests();
    let moved = RefsState {
        refs: Vec::new(),
        head: Some(id(2)),
    };
    assert!(editor.git_log_refs(load, RefsFor::Refresh, Ok(moved)));
    let reload = editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Git(GitRequest::LogLoad {
                load,
                start: LogStart::Repo(_),
                graph,
                ..
            }) => Some((load, graph)),
            _ => None,
        });
    let (load, graph) = reload.unwrap_or_else(|| panic!("no reload"));
    let mut commits = chain(3);
    commits[0].refs = vec![named(RefKind::Local, "main")];
    commits[1].refs = vec![named(RefKind::Head, "HEAD")];
    Feed::new(graph).send(&mut editor, load, &commits, true);
    assert_eq!(cursor_line(&editor), 1);
}

#[test]
fn the_current_branch_or_a_detached_head_alone_is_already_there() {
    let (mut editor, _) = switch_log(vec![named(RefKind::Head, "main")]);
    type_keys(&mut editor, "c");
    assert_eq!(editor.message(), Some("already on main"));
    let (mut editor, _) = switch_log(vec![named(RefKind::Head, "HEAD")]);
    type_keys(&mut editor, "c");
    assert_eq!(editor.message(), Some("already at 0000000"));
    assert_eq!(editor.prompt(), None);
    assert_eq!(switch_requests(&mut editor), []);
}

#[test]
fn switch_refuses_outside_the_log_and_with_modified_files() {
    let mut editor = keyed("");
    run(&mut editor, "git_log_switch").unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.message(), Some("not in the git log"));
    editor.open_file(
        PathBuf::from("/r/a.txt"),
        FileText::new(Rope::from_str("text\n")),
        Place::Focused,
    );
    type_keys(&mut editor, "i x esc");
    let (load, graph) = opened(&mut editor);
    let mut commits = chain(3);
    commits[0].refs = vec![named(RefKind::Local, "dev")];
    Feed::new(graph).send(&mut editor, load, &commits, true);
    editor.take_requests();
    type_keys(&mut editor, "c");
    assert_eq!(editor.message(), Some("save or close modified files first"));
    assert_eq!(switch_requests(&mut editor), []);
}

/// The load taken: its number, ref and file.
pub(crate) fn file_load(
    editor: &mut Editor,
) -> Option<(u64, SharedGraph, Option<String>, Option<PathBuf>)> {
    editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Git(GitRequest::LogLoad {
                load,
                scope,
                file,
                graph,
                ..
            }) => Some((load, graph, scope, file)),
            _ => None,
        })
}

fn focus_repo_file(editor: &mut Editor) -> DocumentId {
    let path = PathBuf::from("/r/a.txt");
    let doc = editor.open_document(Rope::from_str("text\n"), Some(path.clone()));
    editor
        .show_document(doc)
        .unwrap_or_else(|err| panic!("{err}"));
    assert!(editor.set_git_repo(doc, &path, Some(repo())));
    editor.take_requests();
    doc
}

#[test]
fn a_file_history_replaces_the_log_and_the_whole_log_comes_back() {
    let mut editor = keyed("");
    let (load, graph) = opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(3), true);
    let log = editor.git_log_document();
    let file = focus_repo_file(&mut editor);
    type_keys(&mut editor, "space g L");
    let path = Some(PathBuf::from("/r/a.txt"));
    let (load, graph, scope, asked) = file_load(&mut editor).unwrap_or_else(|| panic!());
    assert_eq!((scope, &asked), (None, &path));
    assert_eq!(
        editor.focused_view().document(),
        file,
        "the file stays until its history comes"
    );
    Feed::new(graph).send(&mut editor, load, &chain(2), true);
    assert_eq!(Some(editor.focused_view().document()), log);
    run(&mut editor, "git_log_order").unwrap_or_else(|err| panic!("{err}"));
    let (load, graph, _, asked) = file_load(&mut editor).unwrap_or_else(|| panic!());
    assert_eq!(asked, path, "another order keeps the file");
    Feed::new(graph).send(&mut editor, load, &chain(2), true);
    type_keys(&mut editor, "space g l");
    let (_, _, scope, asked) = file_load(&mut editor).unwrap_or_else(|| panic!());
    assert_eq!((scope, asked), (None, None));
}

#[test]
fn a_failed_file_history_leaves_the_log_as_it_was() {
    let mut editor = keyed("");
    let (load, graph) = opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(3), true);
    let file = focus_repo_file(&mut editor);
    type_keys(&mut editor, "space g L");
    let (load, ..) = file_load(&mut editor).unwrap_or_else(|| panic!());
    assert!(editor.git_log_failed(load, "a.txt has no commits"));
    assert_eq!(editor.message(), Some("a.txt has no commits"));
    assert_eq!(editor.focused_view().document(), file);
    assert_eq!(log_text(&editor).lines().count(), 3);
    run(&mut editor, "git_log_order").unwrap_or_else(|err| panic!("{err}"));
    let (.., asked) = file_load(&mut editor).unwrap_or_else(|| panic!());
    assert_eq!(asked, None);
}

#[test]
fn a_file_history_filters_by_ref_from_head() {
    let mut editor = keyed("");
    focus_repo_file(&mut editor);
    type_keys(&mut editor, "space g L");
    let (load, graph, ..) = file_load(&mut editor).unwrap_or_else(|| panic!());
    Feed::new(graph).send(&mut editor, load, &chain(2), true);
    type_keys(&mut editor, "P");
    let state = RefsState {
        refs: vec![RefEntry {
            kind: RefKind::Local,
            name: "side".into(),
            target: id(1),
            current: false,
            track: None,
            date: 0,
        }],
        head: None,
    };
    assert!(editor.git_log_refs(load, RefsFor::Picker { filter: true }, Ok(state)));
    let first = editor
        .picker()
        .and_then(|picker| picker.row(0))
        .map(|item| item.0.cells[2].text.to_string());
    assert_eq!(first.as_deref(), Some("HEAD"));
    type_keys(&mut editor, "down ret");
    let (_, _, scope, asked) = file_load(&mut editor).unwrap_or_else(|| panic!());
    assert_eq!(scope.as_deref(), Some("side"));
    assert_eq!(asked, Some(PathBuf::from("/r/a.txt")));
}

#[test]
fn ret_in_the_details_of_a_file_history_opens_the_file() {
    let mut editor = keyed("");
    focus_repo_file(&mut editor);
    type_keys(&mut editor, "space g L");
    let (load, graph, ..) = file_load(&mut editor).unwrap_or_else(|| panic!());
    let commit = chain(1).remove(0);
    let laid = {
        let mut graph = graph.lock();
        let mut laid = graph.push(std::slice::from_ref(&commit));
        laid.extend(graph.finish());
        laid.remove(0)
    };
    let changed = ChangedFile {
        change: FileChange::Added,
        path: PathBuf::from("a.txt"),
        old: None,
        new: Some(FileSide { blob: Some(id(9)) }),
        before: None,
        added: Some(1),
        deleted: Some(0),
    };
    let at = commit.id.clone();
    assert!(editor.git_log_batch(
        load,
        LogBatch {
            repo: Some(repo()),
            refs: Some(RefsState::default()),
            rows: vec![LogRow {
                commit,
                file: Some(Box::new(changed.clone())),
                graph: laid,
            }],
            done: true,
        },
    ));
    let details = Details {
        id: at.clone(),
        parents: Vec::new(),
        author: "Ann".into(),
        mail: "ann@example.com".into(),
        date: "2026-10-02 14:03".into(),
        message: "Add it".into(),
        files: Vec::new(),
        more: 0,
    };
    let mut opened_by = |key: &str| {
        assert!(editor.git_log_details(load, &at, Ok((details.clone(), None))));
        assert!(editor.popups().hover().is_some());
        editor.take_requests();
        type_keys(&mut editor, key);
        assert!(editor.popups().hover().is_none());
        editor
            .take_requests()
            .into_iter()
            .find_map(|request| match request {
                Request::Git(GitRequest::CommitFile { file, .. }) => Some((file.id, file.file)),
                _ => None,
            })
    };
    assert_eq!(opened_by("l"), None);
    assert_eq!(opened_by("ret"), Some((at.clone(), changed)));
}

#[test]
fn a_file_history_needs_a_file_in_a_repository() {
    let mut editor = keyed("");
    let doc = editor.open_document(Rope::from_str("x\n"), Some(PathBuf::from("/t/b.rs")));
    editor
        .show_document(doc)
        .unwrap_or_else(|err| panic!("{err}"));
    type_keys(&mut editor, "space g L");
    assert_eq!(editor.message(), Some("b.rs is not in a git repository"));
    assert!(file_load(&mut editor).is_none());
}

fn show(editor: &mut Editor, document: DocumentId) {
    editor
        .show_document(document)
        .unwrap_or_else(|err| panic!("{err}"));
}

fn log_document(editor: &Editor) -> DocumentId {
    editor
        .git_log_document()
        .unwrap_or_else(|| panic!("no log"))
}

fn select_line(editor: &mut Editor, line: usize) {
    let pos = editor.focused_document().text().line_to_char(line);
    let view = editor.focused();
    editor
        .set_selection(view, Selection::point(pos))
        .unwrap_or_else(|err| panic!("{err}"));
}

/// The rows of `commits`, the log's last ones, laid out in `graph`.
fn laid(graph: &SharedGraph, commits: &[Commit]) -> Vec<LogRow> {
    let mut graph = graph.lock();
    let mut rows = graph.push(commits);
    rows.extend(graph.finish());
    commits
        .iter()
        .cloned()
        .zip(rows)
        .map(|(commit, graph)| LogRow {
            commit,
            file: None,
            graph,
        })
        .collect()
}

fn batch(rows: Vec<LogRow>, done: bool) -> LogBatch {
    LogBatch {
        repo: Some(repo()),
        refs: Some(RefsState::default()),
        rows,
        done,
    }
}

/// `chain(n)` loaded to its end; the load.
fn loaded(editor: &mut Editor, n: usize) -> u64 {
    let (load, graph) = opened(editor);
    assert!(Feed::new(graph).send(editor, load, &chain(n), true));
    editor.take_requests();
    load
}

/// Loads the log again in the other order; its load.
fn reordered(editor: &mut Editor) -> (u64, SharedGraph) {
    run(editor, "git_log_order").unwrap_or_else(|err| panic!("{err}"));
    let (load, graph, ..) = file_load(editor).unwrap_or_else(|| panic!("no reload"));
    (load, graph)
}

#[test]
fn the_view_of_a_log_has_its_rows_lanes_and_line_information() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    let rows = laid(&graph, &chain(2));
    let first = rows[0].graph.clone();
    assert!(editor.git_log_batch(load, batch(rows, true)));
    let view = editor
        .git_log_view(log_document(&editor))
        .unwrap_or_else(|| panic!("no view"));
    assert!(!view.is_empty());
    assert_eq!((view.len(), view.lanes()), (2, 1));
    assert_eq!(view.graph_row(0), Some(&first));
    assert_eq!(view.graph_row(2), None);
    assert_eq!(view.commit(0).map(|commit| &commit.id), Some(&id(2)));
    assert_eq!(view.commit(2), None);
    assert_eq!(editor.git_log_repo(), Some(&repo()));
    let refs = view.info(0).map(|info| info.refs.clone());
    assert_eq!(refs, Some(vec![(0..4, RefKind::Head)]));
    let scratch = editor.open_document(Rope::from("x"), None);
    assert!(editor.git_log_view(scratch).is_none());
}

#[test]
fn an_empty_log_has_one_lane_and_no_highlight() {
    let mut editor = on();
    let (load, _) = opened(&mut editor);
    assert!(editor.git_log_batch(load, batch(Vec::new(), true)));
    let view = editor
        .git_log_view(log_document(&editor))
        .unwrap_or_else(|| panic!("no view"));
    assert!(view.is_empty());
    assert_eq!(view.lanes(), 1);
    assert_eq!(editor.git_log_highlight(editor.focused()), None);
}

#[test]
fn a_dot_alone_in_the_third_lane_makes_three_lanes() {
    let mut editor = on();
    let (load, _) = opened(&mut editor);
    let row = LogRow {
        commit: chain(1).remove(0),
        file: None,
        graph: GraphRow {
            lane: 2,
            color: 0,
            kind: RowKind::Normal,
            segments: Vec::new(),
            cuts: Vec::new(),
        },
    };
    assert!(editor.git_log_batch(load, batch(vec![row], true)));
    let lanes = editor
        .git_log_view(log_document(&editor))
        .map(|view| view.lanes());
    assert_eq!(lanes, Some(3));
}

#[test]
fn a_line_or_a_cut_right_of_the_dot_widens_the_graph() {
    let lanes = |change: &dyn Fn(&mut GraphRow)| {
        let mut editor = on();
        let (load, graph) = opened(&mut editor);
        let mut rows = laid(&graph, &chain(2));
        change(&mut rows[0].graph);
        assert!(editor.git_log_batch(load, batch(rows, true)));
        editor
            .git_log_view(log_document(&editor))
            .map(|view| view.lanes())
    };
    assert_eq!(lanes(&|row| row.segments[0].to_lane = 3), Some(4));
    let cut = |row: &mut GraphRow| {
        row.cuts.push(GraphCut {
            lane: 3,
            color: 0,
            kind: CutKind::Down,
            edge: row.segments[0].edge,
        });
    };
    assert_eq!(lanes(&cut), Some(4));
}

#[test]
fn the_ages_come_from_the_editors_clock() {
    let mut editor = on();
    editor.set_wall_clock(|| 7_200);
    loaded(&mut editor, 1);
    assert!(log_text(&editor).contains(" 2 h "), "{}", log_text(&editor));
}

#[test]
fn the_highlight_follows_the_cursor_and_new_rows() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    let commits = chain(8);
    let mut feed = Feed::new(graph);
    feed.send(&mut editor, load, &commits[..4], false);
    let lit = |editor: &Editor| {
        let set = editor
            .git_log_highlight(editor.focused())
            .unwrap_or_else(|| panic!("no highlight"));
        (0..8).filter(|&row| set.contains(row)).collect::<Vec<_>>()
    };
    assert_eq!(lit(&editor), [0, 1, 2, 3]);
    select_line(&mut editor, 1);
    assert_eq!(lit(&editor), [1, 2, 3]);
    feed.send(&mut editor, load, &commits[4..], true);
    assert_eq!(lit(&editor), [1, 2, 3, 4, 5, 6, 7]);
    let scratch = editor.open_document(Rope::from("x"), None);
    show(&mut editor, scratch);
    assert_eq!(editor.git_log_highlight(editor.focused()), None);
}

#[test]
fn leaving_a_file_history_keeps_the_order() {
    let mut editor = keyed("");
    loaded(&mut editor, 2);
    let (load, graph) = reordered(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(2), true);
    focus_repo_file(&mut editor);
    type_keys(&mut editor, "space g L");
    let (load, graph, ..) = file_load(&mut editor).unwrap_or_else(|| panic!());
    Feed::new(graph).send(&mut editor, load, &chain(2), true);
    editor.take_requests();
    type_keys(&mut editor, "space g l");
    let asked = editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Git(GitRequest::LogLoad { order, file, .. }) => Some((order, file)),
            _ => None,
        });
    assert_eq!(asked, Some((Order::Date, None)));
}

#[test]
fn a_file_history_loaded_again_keeps_its_place_and_another_starts_at_its_top() {
    let mut editor = keyed("");
    focus_repo_file(&mut editor);
    type_keys(&mut editor, "space g L");
    let (load, graph, ..) = file_load(&mut editor).unwrap_or_else(|| panic!());
    Feed::new(graph).send(&mut editor, load, &chain(3), true);
    let log = log_document(&editor);
    select_line(&mut editor, 1);
    focus_repo_file(&mut editor);
    type_keys(&mut editor, "space g L");
    let (load, graph, ..) = file_load(&mut editor).unwrap_or_else(|| panic!());
    Feed::new(graph).send(&mut editor, load, &chain(3), true);
    assert_eq!(editor.focused_view().document(), log);
    assert_eq!(cursor_line(&editor), 1);
    let path = PathBuf::from("/r/b.txt");
    let other = editor.open_document(Rope::from_str("text\n"), Some(path.clone()));
    show(&mut editor, other);
    assert!(editor.set_git_repo(other, &path, Some(repo())));
    editor.take_requests();
    type_keys(&mut editor, "space g L");
    let (load, graph, _, file) = file_load(&mut editor).unwrap_or_else(|| panic!());
    assert_eq!(file, Some(path));
    Feed::new(graph).send(&mut editor, load, &chain(3), true);
    assert_eq!(editor.focused_view().document(), log);
    assert_eq!(cursor_line(&editor), 0);
}

#[test]
fn a_reload_before_the_history_came_still_shows_it() {
    let mut editor = keyed("");
    loaded(&mut editor, 3);
    let file = focus_repo_file(&mut editor);
    type_keys(&mut editor, "space g L");
    let (first, ..) = file_load(&mut editor).unwrap_or_else(|| panic!());
    let (load, graph) = reordered(&mut editor);
    assert!(load > first);
    assert!(!editor.git_log_batch(first, LogBatch::default()));
    assert_eq!(editor.focused_view().document(), file);
    assert!(Feed::new(graph).send(&mut editor, load, &chain(2), true));
    assert_eq!(editor.focused_view().document(), log_document(&editor));
}

#[test]
fn a_new_text_raises_the_version_and_moves_only_the_views_on_the_log() {
    let mut editor = on();
    let first = loaded(&mut editor, 3);
    let log = log_document(&editor);
    let version = |editor: &Editor| {
        editor
            .document(log)
            .map_or_else(|err| panic!("{err}"), glyph_editor::Document::version)
    };
    let shown = version(&editor);
    run(&mut editor, "vsplit").unwrap_or_else(|err| panic!("{err}"));
    let scratch = editor.open_document(Rope::from("some text"), None);
    show(&mut editor, scratch);
    let view = editor.focused();
    editor
        .set_selection(view, Selection::single(2, 4))
        .unwrap_or_else(|err| panic!("{err}"));
    let (load, graph) = reordered(&mut editor);
    assert!(!editor.git_log_batch(first, LogBatch::default()));
    assert!(Feed::new(graph).send(&mut editor, load, &chain(3), true));
    let reloaded = version(&editor);
    assert!(reloaded > shown, "{reloaded} after {shown}");
    assert_eq!(editor.focused_view().document(), scratch);
    assert_eq!(
        editor.focused_view().selection(),
        &Selection::single(2, 4),
        "another document's view stays"
    );
    show(&mut editor, log);
    editor
        .set_view_size(view, 10, 90)
        .unwrap_or_else(|err| panic!("{err}"));
    let fitted = version(&editor);
    assert!(fitted > reloaded, "{fitted} after {reloaded}");
}

#[test]
fn only_another_width_lays_the_lines_out_again_and_cursors_keep_their_place() {
    let mut editor = on();
    loaded(&mut editor, 3);
    let log = log_document(&editor);
    let version = |editor: &Editor| {
        editor
            .document(log)
            .map_or_else(|err| panic!("{err}"), glyph_editor::Document::version)
    };
    let size = |editor: &mut Editor, view, rows, columns| {
        editor
            .set_view_size(view, rows, columns)
            .unwrap_or_else(|err| panic!("{err}"));
    };
    let view = editor.focused();
    size(&mut editor, view, 10, 80);
    let at = editor.focused_document().text().line_to_char(1) + 1;
    editor
        .set_selection(view, Selection::point(at))
        .unwrap_or_else(|err| panic!("{err}"));
    run(&mut editor, "vsplit").unwrap_or_else(|err| panic!("{err}"));
    let scratch = editor.open_document(Rope::from("some text"), None);
    show(&mut editor, scratch);
    let other = editor.focused();
    editor
        .set_selection(other, Selection::single(2, 4))
        .unwrap_or_else(|err| panic!("{err}"));
    let first = version(&editor);
    size(&mut editor, view, 12, 80);
    assert_eq!(version(&editor), first, "the same width");
    size(&mut editor, view, 12, 100);
    assert_eq!(version(&editor), first + 1);
    let text = editor
        .document(log)
        .map_or_else(|err| panic!("{err}"), |doc| doc.text().clone());
    assert_eq!(
        editor.view(view).map(|v| v.selection().primary()),
        Ok(Range::point(text.line_to_char(1) + 1))
    );
    assert_eq!(editor.focused_view().selection(), &Selection::single(2, 4));
    editor
        .close_view(view)
        .unwrap_or_else(|err| panic!("{err}"));
    size(&mut editor, other, 12, 90);
    assert_eq!(version(&editor), first + 1, "no view shows the log");
}

#[test]
fn more_is_asked_a_thousand_rows_past_the_last_one_shown() {
    let asks = |rows: usize| {
        let mut editor = on();
        let view = editor.focused();
        editor
            .set_view_size(view, 10, 80)
            .unwrap_or_else(|err| panic!("{err}"));
        let (load, graph) = opened(&mut editor);
        let rows = laid(&graph, &chain(rows));
        assert!(editor.git_log_batch(load, batch(rows, false)));
        assert_eq!(editor.focused_view().document(), log_document(&editor));
        editor
            .take_requests()
            .contains(&Request::Git(GitRequest::LogMore { load }))
    };
    assert!(asks(1_010));
    assert!(!asks(1_011));
}

/// The refs asked for, by purpose.
fn refs_asked(editor: &mut Editor) -> Vec<RefsFor> {
    editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Git(GitRequest::LogRefs { purpose, .. }) => Some(purpose),
            _ => None,
        })
        .collect()
}

#[test]
fn while_the_log_loads_only_a_picker_reads_the_refs() {
    let mut editor = on();
    loaded(&mut editor, 2);
    reordered(&mut editor);
    editor.refresh_git_log();
    assert_eq!(refs_asked(&mut editor), []);
    run(&mut editor, "git_log_filter").unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(refs_asked(&mut editor), [RefsFor::Picker { filter: true }]);
}

fn side() -> RefsState {
    RefsState {
        refs: vec![RefEntry {
            kind: RefKind::Local,
            name: "side".into(),
            target: id(1),
            current: false,
            track: None,
            date: 0,
        }],
        head: None,
    }
}

#[test]
fn refs_go_to_the_picker_that_waits_for_them_and_to_no_other() {
    let mut editor = keyed("");
    let load = loaded(&mut editor, 2);
    let purpose = RefsFor::Picker { filter: false };
    type_keys(&mut editor, "p");
    assert_eq!(refs_asked(&mut editor), [purpose]);
    assert!(editor.git_log_refs(load, purpose, Ok(side())));
    type_keys(&mut editor, "esc");
    run(&mut editor, "picker_resume").unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(refs_asked(&mut editor), [purpose]);
    assert_eq!(editor.picker().map(glyph_editor::Picker::len), Some(0));
    assert!(editor.git_log_refs(load, purpose, Ok(side())));
    assert_eq!(crate::picker::rows(&editor), ["branch  side"]);
    type_keys(&mut editor, "esc");
    run(&mut editor, "command_palette").unwrap_or_else(|err| panic!("{err}"));
    let listed = editor.picker().map(|picker| picker.items().len());
    assert!(editor.git_log_refs(load, purpose, Ok(side())));
    assert_eq!(editor.picker().map(|picker| picker.items().len()), listed);
}

#[test]
fn a_ref_picker_does_not_resume_without_a_log() {
    let mut editor = keyed("");
    let load = loaded(&mut editor, 2);
    type_keys(&mut editor, "p");
    assert!(editor.git_log_refs(load, RefsFor::Picker { filter: false }, Ok(side())));
    type_keys(&mut editor, "esc");
    run(&mut editor, "buffer_close").unwrap_or_else(|err| panic!("{err}"));
    run(&mut editor, "picker_resume").unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.message(), Some("the git log is not open"));
    assert!(editor.picker().is_none());
    let (load, _) = opened(&mut editor);
    let without_repo = LogBatch {
        repo: None,
        ..batch(Vec::new(), true)
    };
    assert!(editor.git_log_batch(load, without_repo));
    editor.set_message("shown");
    run(&mut editor, "picker_resume").unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.message(), Some("the git log is not open"));
    assert!(editor.picker().is_none());
}

#[test]
fn details_open_after_the_refs_of_the_row_they_are_of() {
    let mut editor = on();
    let (load, graph) = opened(&mut editor);
    let mut commits = chain(3);
    commits[1].refs = vec![named(RefKind::Local, "dev"), named(RefKind::Tag, "v1")];
    Feed::new(graph).send(&mut editor, load, &commits, true);
    select_line(&mut editor, 1);
    let details = |of: usize| Details {
        id: id(of),
        parents: Vec::new(),
        author: "Ann".into(),
        mail: "ann@example.com".into(),
        date: "2026-10-02 14:03".into(),
        message: "Add it".into(),
        files: Vec::new(),
        more: 0,
    };
    assert!(!editor.git_log_details(load + 7, &id(2), Ok((details(2), None))));
    assert!(editor.git_log_details(load, &id(3), Ok((details(3), None))));
    assert!(editor.popups().hover().is_none(), "of another row");
    assert!(editor.git_log_details(load, &id(2), Ok((details(2), None))));
    let line = editor.focused_document().text().line_to_char(1);
    assert_eq!(
        editor
            .popups()
            .hover()
            .map(glyph_editor::HoverPopup::anchor),
        Some(line + "dev v1 ".len())
    );
}

#[test]
fn switch_lists_the_known_refs_by_kind_and_name_with_none_current() {
    let mut editor = keyed("");
    let (load, graph) = opened(&mut editor);
    let mut commits = chain(2);
    commits[0].refs = vec![
        named(RefKind::Local, "v1"),
        named(RefKind::Tag, "v1"),
        named(RefKind::Local, "dev"),
    ];
    let known = |kind, name: &str, current, date| RefEntry {
        kind,
        name: name.into(),
        target: id(2),
        current,
        track: None,
        date,
    };
    let refs = RefsState {
        refs: vec![
            known(RefKind::Local, "dev", true, 7),
            known(RefKind::Local, "v1", false, 5),
            known(RefKind::Tag, "v1", false, 9),
        ],
        head: Some(id(2)),
    };
    Feed::new(graph)
        .with_refs(refs)
        .send(&mut editor, load, &commits, true);
    type_keys(&mut editor, "c");
    let rows: Vec<[String; 3]> = editor.picker().map_or_default(|picker| {
        (0..picker.len())
            .filter_map(|n| picker.row(n))
            .map(|(item, _)| [0, 1, 2].map(|n| item.cells[n].text.to_string()))
            .collect()
    });
    assert_eq!(
        rows,
        [
            ["", "tag", "v1"],
            ["", "branch", "dev"],
            ["", "branch", "v1"]
        ]
    );
}

#[test]
fn the_log_is_never_wrapped() {
    let mut editor = on();
    loaded(&mut editor, 3);
    let view = editor.focused();
    assert_eq!(editor.set_view_width(view, 101.0), Ok(()));
    editor.set_measure(glyph_editor::Measure::cells(10.0, 4));
    editor.set_soft_wrap(true);
    assert!(!editor.wraps(view));
}
