use std::path::PathBuf;
use std::time::{Duration, Instant};

use glyph_core::{Rope, Selection};
use glyph_editor::{
    BLAME_REST, BlameRead, DocumentId, Editor, GitRequest, LogStart, Mode, ObjectId, RefEntry,
    RefKind, RefsFor, RefsState, Repo, Request,
};

use crate::git_log::{keyed, type_keys};

const A: &str = "3a79530629e50203bae764a187fd5928edb76c4f";
const B: &str = "7ddf7049b3965046339f7bd751a5d45ed5922402";
const ZERO: &str = "0000000000000000000000000000000000000000";
const NOW: u64 = 1_797_331_085 + 3 * 86_400;

fn repo() -> Repo {
    Repo {
        root: PathBuf::from("/r"),
        git_dir: PathBuf::from("/r/.git"),
        common_dir: PathBuf::from("/r/.git"),
    }
}

fn commit(id: &str, line: usize, author: &str, summary: &str, file: &str) -> String {
    format!(
        "{id} {line} {line} 1\nauthor {author}\nauthor-mail <{author}@example.com>\nauthor-time 1797331085\nauthor-tz +0200\nsummary {summary}\nfilename {file}\n\tx\n"
    )
}

/// Line 0 by Ann in `A`, line 1 by Bo in `B` under an older name, line 2
/// not committed.
fn read() -> BlameRead {
    let out = [
        commit(A, 1, "Ann", "First commit", "a.rs"),
        commit(B, 2, "Bo", "Second", "old.rs"),
        commit(
            ZERO,
            3,
            "External file (--contents)",
            "Version of a.rs",
            "a.rs",
        ),
    ]
    .concat();
    BlameRead {
        blame: glyph_git::parse_blame(out.as_bytes()).unwrap_or_else(|| panic!("unreadable")),
        path: "a.rs".to_owned(),
    }
}

fn now() -> u64 {
    NOW
}

/// A keyed editor with `/r/a.rs` focused in its repository.
fn opened() -> (Editor, DocumentId) {
    let mut editor = keyed("");
    editor.set_wall_clock(now);
    let path = PathBuf::from("/r/a.rs");
    let doc = editor.open_document(Rope::from_str("one\ntwo\nthree\n"), Some(path.clone()));
    editor
        .show_document(doc)
        .unwrap_or_else(|err| panic!("{err}"));
    assert!(editor.set_git_repo(doc, &path, Some(repo())));
    editor.take_requests();
    (editor, doc)
}

fn at_line(editor: &mut Editor, line: usize) {
    let text = editor.focused_document().text().clone();
    let view = editor.focused();
    editor
        .set_selection(view, Selection::point(text.line_to_char(line)))
        .unwrap_or_else(|err| panic!("{err}"));
}

/// The blame requests taken: their sequence, document, path, whether
/// commanded and the text.
fn blames(editor: &mut Editor) -> Vec<(u64, DocumentId, PathBuf, bool, String)> {
    editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Git(GitRequest::Blame {
                seq,
                document,
                repo: asked,
                path,
                text,
                bom,
                commanded,
            }) => {
                assert_eq!(asked, repo());
                assert!(!bom);
                Some((seq, document, path, commanded, text.to_string()))
            }
            _ => None,
        })
        .collect()
}

fn popup_text(editor: &Editor) -> Option<String> {
    let hover = editor.popups().hover()?;
    let rows: Vec<String> = hover
        .markup()
        .rows(80)
        .iter()
        .map(|row| row.text.clone())
        .collect();
    Some(rows.join("\n"))
}

#[test]
fn the_popup_asks_once_then_opens_on_the_line_still_under_the_cursor() {
    let (mut editor, doc) = opened();
    at_line(&mut editor, 1);
    type_keys(&mut editor, "space g a");
    let asked = blames(&mut editor);
    assert_eq!(asked.len(), 1);
    let (seq, document, path, commanded, text) = asked[0].clone();
    assert_eq!(
        (document, path, commanded),
        (doc, PathBuf::from("/r/a.rs"), true)
    );
    assert_eq!(text, "one\ntwo\nthree\n");
    assert_eq!(popup_text(&editor), None);
    assert!(editor.git_blame(seq, doc, Ok(read())));
    let shown = popup_text(&editor).unwrap_or_else(|| panic!("no popup"));
    assert!(
        shown.starts_with("7ddf704  Bo <Bo@example.com>\n"),
        "{shown}"
    );
    assert!(
        shown.contains("2026-12-15 12:38 +0200 (3 d ago)"),
        "{shown}"
    );
    assert!(shown.contains("as old.rs"), "{shown}");
    assert!(shown.contains("Second"), "{shown}");
    assert!(!editor.git_blame(seq, doc, Ok(read())));
}

#[test]
fn a_second_popup_on_the_same_text_reads_nothing() {
    let (mut editor, doc) = opened();
    type_keys(&mut editor, "space g a");
    let seq = blames(&mut editor)[0].0;
    editor.git_blame(seq, doc, Ok(read()));
    type_keys(&mut editor, "esc");
    at_line(&mut editor, 2);
    type_keys(&mut editor, "space g a");
    assert_eq!(blames(&mut editor), Vec::new());
    assert_eq!(popup_text(&editor).as_deref(), Some("not committed yet"));
}

#[test]
fn a_cursor_moved_before_the_answer_gets_no_popup() {
    let (mut editor, doc) = opened();
    type_keys(&mut editor, "space g a");
    let seq = blames(&mut editor)[0].0;
    at_line(&mut editor, 2);
    editor.git_blame(seq, doc, Ok(read()));
    assert_eq!(popup_text(&editor), None);
}

#[test]
fn an_edit_before_the_answer_asks_again_for_the_new_text() {
    let (mut editor, doc) = opened();
    type_keys(&mut editor, "space g a");
    let seq = blames(&mut editor)[0].0;
    type_keys(&mut editor, "i z esc");
    at_line(&mut editor, 0);
    blames(&mut editor);
    assert!(editor.git_blame(seq, doc, Ok(read())));
    let again = blames(&mut editor);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].4, "zone\ntwo\nthree\n");
    assert_eq!(popup_text(&editor), None);
    editor.git_blame(again[0].0, doc, Ok(read()));
    assert!(popup_text(&editor).is_some_and(|text| text.contains("First commit")));
}

#[test]
fn a_blame_is_asked_for_once_per_text_and_only_the_newest_is_taken() {
    let (mut editor, doc) = opened();
    type_keys(&mut editor, "space g a");
    let first = blames(&mut editor);
    assert_eq!(first.len(), 1);
    type_keys(&mut editor, "space g a");
    assert_eq!(blames(&mut editor), Vec::new(), "on its way");
    type_keys(&mut editor, "i z esc space g a");
    let second = blames(&mut editor);
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].4, "zone\ntwo\nthree\n");
    assert!(!editor.git_blame(first[0].0, doc, Ok(read())));
    assert_eq!(popup_text(&editor), None);
    assert!(editor.git_blame(second[0].0, doc, Ok(read())));
    assert!(popup_text(&editor).is_some());
}

#[test]
fn failures_and_files_outside_a_repository_say_so() {
    let (mut editor, doc) = opened();
    type_keys(&mut editor, "space g a");
    let seq = blames(&mut editor)[0].0;
    editor.git_blame(seq, doc, Err("a.rs is not tracked by git".to_owned()));
    assert_eq!(popup_text(&editor), None);
    assert_eq!(editor.message(), Some("a.rs is not tracked by git"));
    let other = editor.open_document(Rope::from_str("x\n"), Some(PathBuf::from("/t/b.rs")));
    editor
        .show_document(other)
        .unwrap_or_else(|err| panic!("{err}"));
    type_keys(&mut editor, "space g a");
    assert_eq!(blames(&mut editor), Vec::new());
    assert_eq!(editor.message(), Some("b.rs is not in a git repository"));
}

fn hash() -> ObjectId {
    ObjectId::parse(A).unwrap_or_else(|| panic!("{A}"))
}

#[test]
fn y_in_the_popup_copies_the_full_hash() {
    let (mut editor, doc) = opened();
    type_keys(&mut editor, "space g a");
    let seq = blames(&mut editor)[0].0;
    editor.git_blame(seq, doc, Ok(read()));
    type_keys(&mut editor, "y");
    assert_eq!(popup_text(&editor), None);
    let copied: Vec<String> = editor
        .registers()
        .get('+')
        .unwrap_or_default()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(copied, [hash().to_string()]);
    assert_eq!(editor.message(), Some("copied 3a79530"));
}

#[test]
fn ret_in_the_popup_loads_the_log_of_the_repository_at_the_commit() {
    let (mut editor, doc) = opened();
    type_keys(&mut editor, "space g a");
    let seq = blames(&mut editor)[0].0;
    editor.git_blame(seq, doc, Ok(read()));
    type_keys(&mut editor, "ret");
    assert_eq!(popup_text(&editor), None);
    let loads: Vec<LogStart> = editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Git(GitRequest::LogLoad { start, .. }) => Some(start),
            _ => None,
        })
        .collect();
    assert_eq!(loads, [LogStart::Repo(repo())]);
    assert!(editor.git_log_jumping());
    assert_eq!(editor.mode(), Mode::Normal);
}

#[test]
fn keys_of_a_line_not_committed_close_the_popup_and_do_what_they_do() {
    let (mut editor, doc) = opened();
    at_line(&mut editor, 2);
    type_keys(&mut editor, "space g a");
    let seq = blames(&mut editor)[0].0;
    editor.git_blame(seq, doc, Ok(read()));
    type_keys(&mut editor, "y");
    assert_eq!(popup_text(&editor), None);
    assert_eq!(
        editor.registers().get('+').unwrap_or_default(),
        &[] as &[Rope]
    );
    assert!(!editor.git_log_jumping());
}

fn note(editor: &Editor) -> Option<(usize, String)> {
    editor
        .blame_note(editor.focused())
        .map(|note| (note.line, note.text))
}

#[test]
fn the_note_asks_after_the_cursor_rests_and_follows_it() {
    let (mut editor, doc) = opened();
    let start = Instant::now();
    editor.settle_blame(start);
    assert_eq!(editor.deadline(), None);
    type_keys(&mut editor, "space t a");
    assert_eq!(editor.message(), Some("inline blame shown"));
    editor.settle_blame(start);
    assert_eq!(editor.deadline(), Some(start + BLAME_REST));
    at_line(&mut editor, 1);
    let moved = start + Duration::from_millis(300);
    editor.settle_blame(moved);
    editor.tick(start + BLAME_REST);
    assert_eq!(blames(&mut editor), Vec::new());
    editor.tick(moved + BLAME_REST);
    let asked = blames(&mut editor);
    assert_eq!(asked.len(), 1);
    assert!(!asked[0].3);
    assert_eq!(editor.deadline(), None);
    assert_eq!(note(&editor), None);
    editor.git_blame(asked[0].0, doc, Ok(read()));
    assert_eq!(note(&editor), Some((1, "Bo, 3 d ago · Second".to_owned())));
    at_line(&mut editor, 0);
    editor.settle_blame(moved + BLAME_REST);
    assert_eq!(
        note(&editor),
        Some((0, "Ann, 3 d ago · First commit".to_owned()))
    );
    assert_eq!(editor.deadline(), None);
    at_line(&mut editor, 2);
    assert_eq!(note(&editor), Some((2, "not committed yet".to_owned())));
    type_keys(&mut editor, "space t a");
    assert_eq!(note(&editor), None);
}

#[test]
fn the_rest_counts_from_when_the_cursor_came_however_often_it_is_looked_at() {
    let (mut editor, _) = opened();
    editor.set_inline_blame_shown(true);
    let start = Instant::now();
    editor.settle_blame(start);
    editor.settle_blame(start + Duration::from_millis(100));
    assert_eq!(editor.deadline(), Some(start + BLAME_REST));
}

#[test]
fn typing_hides_the_note_and_the_new_text_is_read_after_a_rest() {
    let (mut editor, doc) = opened();
    editor.set_inline_blame_shown(true);
    let start = Instant::now();
    editor.settle_blame(start);
    editor.tick(start + BLAME_REST);
    let seq = blames(&mut editor)[0].0;
    editor.git_blame(seq, doc, Ok(read()));
    assert!(note(&editor).is_some());
    type_keys(&mut editor, "i z");
    let typed = start + Duration::from_secs(1);
    editor.settle_blame(typed);
    assert_eq!(note(&editor), None);
    assert_eq!(editor.deadline(), None);
    type_keys(&mut editor, "esc");
    editor.settle_blame(typed);
    assert_eq!(note(&editor), None);
    editor.tick(typed + BLAME_REST);
    assert_eq!(blames(&mut editor).len(), 1);
}

#[test]
fn a_document_without_a_repository_never_asks() {
    let mut editor = keyed("");
    editor.set_inline_blame_shown(true);
    let doc = editor.open_document(Rope::from_str("x\n"), Some(PathBuf::from("/t/b.rs")));
    editor
        .show_document(doc)
        .unwrap_or_else(|err| panic!("{err}"));
    let start = Instant::now();
    editor.settle_blame(start);
    assert_eq!(editor.deadline(), None);
    editor.tick(start + BLAME_REST);
    assert_eq!(blames(&mut editor), Vec::new());
}

#[test]
fn ret_in_the_popup_goes_to_the_commit_in_the_open_log() {
    use crate::git_log::{Feed, chain, cursor_line, id, opened as log_opened};
    let (mut editor, doc) = opened();
    let (load, graph) = log_opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(3), true);
    editor
        .show_document(doc)
        .unwrap_or_else(|err| panic!("{err}"));
    type_keys(&mut editor, "space g a");
    let seq = blames(&mut editor)[0].0;
    let out = commit(id(2).as_str(), 1, "Ann", "c1", "a.rs");
    let read = BlameRead {
        blame: glyph_git::parse_blame(out.as_bytes()).unwrap_or_else(|| panic!("unreadable")),
        path: "a.rs".to_owned(),
    };
    editor.git_blame(seq, doc, Ok(read));
    type_keys(&mut editor, "ret");
    assert!(
        !editor
            .take_requests()
            .iter()
            .any(|request| matches!(request, Request::Git(GitRequest::LogLoad { .. })))
    );
    assert_eq!(
        editor.git_log_document(),
        Some(editor.focused_view().document())
    );
    assert_eq!(cursor_line(&editor), 1);
}

/// Goes from the blame of `doc`'s first line to its commit, `c1` of
/// `chain`; a blame read before is not asked for again.
fn to_commit(editor: &mut Editor, doc: DocumentId) {
    use crate::git_log::id;
    editor
        .show_document(doc)
        .unwrap_or_else(|err| panic!("{err}"));
    type_keys(editor, "space g a");
    let asked = editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Git(GitRequest::Blame { seq, .. }) => Some(seq),
            _ => None,
        });
    if let Some(seq) = asked {
        let out = commit(id(2).as_str(), 1, "Ann", "c1", "a.rs");
        let read = BlameRead {
            blame: glyph_git::parse_blame(out.as_bytes()).unwrap_or_else(|| panic!("unreadable")),
            path: "a.rs".to_owned(),
        };
        assert!(editor.git_blame(seq, doc, Ok(read)));
    }
    assert!(popup_text(editor).is_some_and(|text| text.starts_with("0000000  Ann")));
    type_keys(editor, "ret");
    assert_eq!(popup_text(editor), None);
}

/// The one load taken, as where it starts, its ref and file.
fn log_load(editor: &mut Editor) -> Option<(LogStart, Option<String>, Option<PathBuf>)> {
    let mut loads: Vec<_> = editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Git(GitRequest::LogLoad {
                start, scope, file, ..
            }) => Some((start, scope, file)),
            _ => None,
        })
        .collect();
    assert!(loads.len() < 2, "{loads:?}");
    loads.pop()
}

#[test]
fn a_commit_opened_while_a_log_first_loads_needs_every_file_s_log() {
    let (mut editor, doc) = opened();
    type_keys(&mut editor, "space g L");
    let file = Some(PathBuf::from("/r/a.rs"));
    let whole = LogStart::Repo(repo());
    assert_eq!(log_load(&mut editor), Some((whole.clone(), None, file)));
    to_commit(&mut editor, doc);
    assert!(editor.git_log_jumping());
    assert_eq!(log_load(&mut editor), Some((whole, None, None)));
    to_commit(&mut editor, doc);
    assert_eq!(log_load(&mut editor), None, "the whole log is on its way");
}

#[test]
fn a_commit_of_another_repository_loads_its_log() {
    use crate::git_log::{Feed, chain, opened as log_opened};
    let other = Repo {
        root: PathBuf::from("/o"),
        git_dir: PathBuf::from("/o/.git"),
        common_dir: PathBuf::from("/o/.git"),
    };
    let (mut editor, _) = opened();
    let (load, graph) = log_opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(3), true);
    let path = PathBuf::from("/o/a.rs");
    let elsewhere = editor.open_document(Rope::from_str("one\n"), Some(path.clone()));
    assert!(editor.set_git_repo(elsewhere, &path, Some(other.clone())));
    editor.take_requests();
    to_commit(&mut editor, elsewhere);
    assert_eq!(
        log_load(&mut editor),
        Some((LogStart::Repo(other), None, None))
    );
}

#[test]
fn a_commit_opened_over_the_log_of_one_ref_loads_every_ref() {
    use crate::git_log::{Feed, chain, file_load, id, opened as log_opened};
    let (mut editor, doc) = opened();
    let (load, graph) = log_opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(3), true);
    type_keys(&mut editor, "P");
    let refs = RefsState {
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
    assert!(editor.git_log_refs(load, RefsFor::Picker { filter: true }, Ok(refs)));
    type_keys(&mut editor, "down ret");
    let (load, graph, scope, _) = file_load(&mut editor).unwrap_or_else(|| panic!("no load"));
    assert_eq!(scope.as_deref(), Some("side"));
    Feed::new(graph).send(&mut editor, load, &chain(1), true);
    to_commit(&mut editor, doc);
    assert_eq!(
        log_load(&mut editor),
        Some((LogStart::Repo(repo()), None, None))
    );
}

#[test]
fn other_keys_close_the_popup_and_copy_nothing() {
    let (mut editor, doc) = opened();
    type_keys(&mut editor, "space g a");
    let seq = blames(&mut editor)[0].0;
    editor.git_blame(seq, doc, Ok(read()));
    assert!(popup_text(&editor).is_some());
    type_keys(&mut editor, "l");
    assert_eq!(popup_text(&editor), None);
    assert!(editor.registers().get('+').is_none_or(<[Rope]>::is_empty));
}

#[test]
fn a_commit_opened_in_a_log_of_another_order_is_shown_there() {
    use crate::git_log::{Feed, chain, cursor_line, file_load, opened as log_opened, run};
    let (mut editor, doc) = opened();
    let (load, graph) = log_opened(&mut editor);
    Feed::new(graph).send(&mut editor, load, &chain(3), true);
    run(&mut editor, "git_log_order").unwrap_or_else(|err| panic!("{err}"));
    let (load, graph, ..) = file_load(&mut editor).unwrap_or_else(|| panic!("no reload"));
    Feed::new(graph).send(&mut editor, load, &chain(3), true);
    to_commit(&mut editor, doc);
    assert_eq!(log_load(&mut editor), None);
    assert_eq!(cursor_line(&editor), 1);
}
