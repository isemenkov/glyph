use std::path::PathBuf;
use std::time::Instant;

use glyph_core::position::{Encoding, LineCol};
use glyph_editor::lsp::workspace_edit::{FileEdit, LspEdit, WorkspaceEdit};
use glyph_editor::{
    Document, Editor, ExplorerMode, FileOp, FileOpFailure, FileOpsOutcome, FileRequest, GitRequest,
    LspRequest, Prompt, PromptKind, Request,
};

use crate::common::keys;
use crate::explorer::{answer, entry, explorer, names, on, open_at, selected_name};
use crate::picker::{editor, open};

fn path(text: &str) -> PathBuf {
    PathBuf::from(text)
}

/// The file operation requests asked for, the others dropped.
pub(crate) fn asked(editor: &mut Editor) -> Vec<Request> {
    editor
        .take_requests()
        .into_iter()
        .filter(|request| {
            matches!(
                request,
                Request::File(FileRequest::FileOp { .. } | FileRequest::ResolveFileOps { .. })
                    | Request::Lsp(LspRequest::WillRenameFiles { .. })
            )
        })
        .collect()
}

/// The one batch asked for, with its id.
fn batch(editor: &mut Editor) -> (u64, Vec<FileOp>) {
    let requests = asked(editor);
    let [Request::File(FileRequest::FileOp { op, ops })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    (*op, ops.clone())
}

/// The renames asked about, answered with `edits`, then the batch.
pub(crate) fn renamed(editor: &mut Editor, edits: Vec<WorkspaceEdit>) -> (u64, Vec<FileOp>) {
    let requests = asked(editor);
    let [Request::Lsp(LspRequest::WillRenameFiles { op, .. })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    editor.will_rename_result(*op, edits);
    batch(editor)
}

pub(crate) fn all_done(editor: &mut Editor, op: u64, ops: Vec<FileOp>) {
    editor.file_ops_done(
        op,
        FileOpsOutcome {
            done: ops,
            ..FileOpsOutcome::default()
        },
    );
}

fn message(editor: &Editor) -> Option<&str> {
    editor.message()
}

#[test]
fn a_makes_a_new_file_under_the_selection() {
    let mut editor = on();
    open_at(&mut editor, &["src/", "a.rs"]);
    keys(&mut editor, "a");
    assert_eq!(explorer(&editor).mode(), ExplorerMode::Edit);
    let edit = explorer(&editor)
        .edit_row()
        .map(|edit| (edit.row, edit.inserted));
    assert_eq!(edit, Some((1, true)));
    keys(&mut editor, "n e w . r s ret");
    let (op, ops) = batch(&mut editor);
    assert_eq!(
        ops,
        [FileOp::Create {
            path: path("/w/new.rs"),
            dir: false,
        }]
    );
    assert_eq!(explorer(&editor).mode(), ExplorerMode::Rows);
    all_done(&mut editor, op, ops);
    assert_eq!(message(&editor), Some("created new.rs"));
    let requests = editor.take_requests();
    assert!(
        requests
            .iter()
            .any(|request| matches!(request, Request::Git(GitRequest::ExplorerStatus { .. }))),
        "{requests:?}"
    );
    let listed = requests.iter().find_map(|request| match request {
        Request::File(FileRequest::ListDir {
            explorer,
            generation,
            ..
        }) => Some((*explorer, *generation)),
        _ => None,
    });
    let (id, generation) = listed.unwrap_or_else(|| panic!("{requests:?}"));
    let entries = ["src/", "a.rs", "new.rs"].map(entry).to_vec();
    assert!(editor.explorer_listed(id, generation, entries, true));
    assert_eq!(selected_name(&editor).as_deref(), Some("new.rs"));
}

#[test]
fn a_trailing_slash_makes_a_directory_and_inner_ones_make_parents() {
    let mut editor = on();
    open_at(&mut editor, &["a.rs"]);
    keys(&mut editor, "a d o c s / ret");
    let (op, ops) = batch(&mut editor);
    assert_eq!(
        ops,
        [FileOp::Create {
            path: path("/w/docs"),
            dir: true,
        }]
    );
    all_done(&mut editor, op, ops);
    answer(&mut editor, &["docs/", "a.rs"]);
    keys(&mut editor, "a x / y . r s ret");
    let (_, ops) = batch(&mut editor);
    assert_eq!(
        ops,
        [FileOp::Create {
            path: path("/w/x/y.rs"),
            dir: false,
        }]
    );
}

#[test]
fn a_bad_name_is_said_and_ret_refused() {
    let mut editor = on();
    open_at(&mut editor, &["src/", "a.rs"]);
    keys(&mut editor, "a a . r s");
    assert_eq!(message(&editor), Some("a.rs already exists"));
    assert_eq!(
        explorer(&editor).edit_row().and_then(|edit| edit.error),
        Some("a.rs already exists")
    );
    keys(&mut editor, "ret");
    assert_eq!(asked(&mut editor), []);
    assert_eq!(explorer(&editor).mode(), ExplorerMode::Edit);
    keys(&mut editor, "C-u . .");
    assert_eq!(message(&editor), Some(".. cannot be a name"));
    keys(&mut editor, "C-u a . r s / b");
    assert_eq!(message(&editor), Some("a.rs is not a directory"));
    keys(&mut editor, "C-u s r c / b . r s");
    assert_eq!(
        explorer(&editor).edit_row().and_then(|edit| edit.error),
        None
    );
    keys(&mut editor, "esc");
    assert_eq!(explorer(&editor).mode(), ExplorerMode::Rows);
    assert!(explorer(&editor).edit_row().is_none());
    assert_eq!(names(&editor), ["src", "a.rs"]);
}

#[test]
fn r_renames_with_the_caret_before_the_extension() {
    let mut editor = on();
    open_at(&mut editor, &["lib.rs", "main.rs"]);
    keys(&mut editor, "r");
    let edit = explorer(&editor)
        .edit_row()
        .map(|edit| (edit.text.to_owned(), edit.cursor));
    assert_eq!(edit, Some(("lib.rs".to_owned(), 3)));
    keys(&mut editor, "_ x ret");
    let (_, ops) = renamed(&mut editor, Vec::new());
    assert_eq!(
        ops,
        [FileOp::Rename {
            from: path("/w/lib.rs"),
            to: path("/w/lib_x.rs"),
        }]
    );
    keys(&mut editor, "esc");
}

#[test]
fn shift_r_puts_the_caret_at_the_end_and_the_same_name_does_nothing() {
    let mut editor = on();
    open_at(&mut editor, &["lib.rs"]);
    keys(&mut editor, "R");
    let cursor = explorer(&editor).edit_row().map(|edit| edit.cursor);
    assert_eq!(cursor, Some(6));
    keys(&mut editor, "ret");
    assert_eq!(asked(&mut editor), []);
    assert_eq!(message(&editor), None);
    assert_eq!(explorer(&editor).mode(), ExplorerMode::Rows);
    keys(&mut editor, "R C-u s u b / l i b . r s ret");
    let (_, ops) = renamed(&mut editor, Vec::new());
    assert_eq!(
        ops,
        [FileOp::Move {
            from: path("/w/lib.rs"),
            to: path("/w/sub/lib.rs"),
        }]
    );
}

#[test]
fn a_renamed_open_document_keeps_its_text_and_unsaved_changes() {
    let mut editor = on();
    let doc = open(&mut editor, "/w/a.rs", "fn a() {}\n");
    keys(&mut editor, "i X esc");
    open_at(&mut editor, &["a.rs"]);
    keys(&mut editor, "R C-u b . t o m l ret");
    let (op, ops) = renamed(&mut editor, Vec::new());
    all_done(&mut editor, op, ops);
    let document = editor.document(doc).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(document.path(), Some(path("/w/b.toml").as_path()));
    assert!(document.is_modified());
    assert_eq!(document.text().to_string(), "Xfn a() {}\n");
    assert_eq!(message(&editor), Some("renamed a.rs to b.toml"));
}

#[test]
fn a_moved_directory_takes_every_document_below_and_closed_spots() {
    let mut editor = editor();
    let a = open(&mut editor, "/w/src/a.rs", "a");
    let b = open(&mut editor, "/w/src/deep/b.rs", "b");
    let other = open(&mut editor, "/w/srcs/c.rs", "c");
    let followed = {
        let mut on = editor;
        let outcome = FileOpsOutcome {
            done: vec![FileOp::Move {
                from: path("/w/src"),
                to: path("/w/lib"),
            }],
            ..FileOpsOutcome::default()
        };
        on.run_typed("explorer-move /w/x", Instant::now())
            .unwrap_or_else(|err| panic!("{err}"));
        let requests = asked(&mut on);
        let [Request::File(FileRequest::ResolveFileOps { op, .. })] = requests.as_slice() else {
            panic!("{requests:?}");
        };
        let op = *op;
        on.file_ops_resolved(
            op,
            vec![FileOp::Move {
                from: path("/w/src"),
                to: path("/w/lib"),
            }],
        );
        renamed(&mut on, Vec::new());
        let followed = on.file_ops_done(op, outcome);
        let path_of = |id| {
            on.document(id)
                .ok()
                .and_then(|doc| doc.path().map(PathBuf::from))
        };
        assert_eq!(path_of(a), Some(path("/w/lib/a.rs")));
        assert_eq!(path_of(b), Some(path("/w/lib/deep/b.rs")));
        assert_eq!(path_of(other), Some(path("/w/srcs/c.rs")));
        followed
    };
    assert_eq!(followed.moved.len(), 2);
}

#[test]
fn d_asks_and_y_trashes_leaving_the_document_open_as_deleted() {
    let mut editor = on();
    let doc = open(&mut editor, "/w/b.rs", "b");
    open_at(&mut editor, &["a.rs", "b.rs", "c.rs"]);
    keys(&mut editor, "j d");
    assert_eq!(explorer(&editor).question(), Some("trash b.rs?  y / n"));
    assert_eq!(asked(&mut editor), []);
    keys(&mut editor, "y");
    assert_eq!(explorer(&editor).question(), None);
    let (op, ops) = batch(&mut editor);
    assert_eq!(
        ops,
        [FileOp::Trash {
            path: path("/w/b.rs")
        }]
    );
    let followed = editor.file_ops_done(
        op,
        FileOpsOutcome {
            done: ops,
            ..FileOpsOutcome::default()
        },
    );
    assert_eq!(followed.removed, [doc]);
    assert_eq!(message(&editor), Some("trashed b.rs"));
    assert!(editor.document(doc).is_ok_and(Document::is_modified));
    answer(&mut editor, &["a.rs", "c.rs"]);
    assert_eq!(selected_name(&editor).as_deref(), Some("c.rs"));
}

#[test]
fn the_question_names_marked_rows_and_unsaved_changes_and_n_keeps_them() {
    let mut editor = on();
    open(&mut editor, "/w/c.rs", "c");
    keys(&mut editor, "i X esc");
    open_at(&mut editor, &["a.rs", "b.rs", "c.rs", "d.rs", "e.rs"]);
    keys(&mut editor, "space space space space");
    assert_eq!(explorer(&editor).marked_count(), 4);
    keys(&mut editor, "d");
    assert_eq!(
        explorer(&editor).question(),
        Some("trash 4 items: a.rs, b.rs, c.rs and 1 more? c.rs has unsaved changes  y / n")
    );
    keys(&mut editor, "n");
    assert_eq!(asked(&mut editor), []);
    assert_eq!(message(&editor), Some("nothing deleted"));
    assert!(editor.explorer().is_some());
}

#[test]
fn no_trash_asks_to_delete_for_good() {
    let mut editor = on();
    open_at(&mut editor, &["a.rs", "b.rs"]);
    keys(&mut editor, "space space d y");
    let (op, ops) = batch(&mut editor);
    editor.file_ops_done(
        op,
        FileOpsOutcome {
            done: Vec::new(),
            skipped: Vec::new(),
            failed: Some(FileOpFailure {
                message: "read-only file system".to_owned(),
                no_trash: true,
            }),
        },
    );
    assert_eq!(ops.len(), 2);
    assert_eq!(
        explorer(&editor).question(),
        Some("cannot trash a.rs: read-only file system; delete it for good?  y / n")
    );
    keys(&mut editor, "y");
    let (_, ops) = batch(&mut editor);
    assert_eq!(
        ops,
        [
            FileOp::Remove {
                path: path("/w/a.rs")
            },
            FileOp::Trash {
                path: path("/w/b.rs")
            },
        ]
    );
}

#[test]
fn marked_rows_are_copied_into_another_directory() {
    let mut editor = on();
    open_at(&mut editor, &["sub/", "a.rs", "b.rs"]);
    keys(&mut editor, "j space space y");
    assert_eq!(editor.explorer_taken(), Some((2, true)));
    keys(&mut editor, "g g l");
    answer(&mut editor, &["b.rs"]);
    keys(&mut editor, "p");
    let (op, ops) = batch(&mut editor);
    assert_eq!(
        ops,
        [
            FileOp::Copy {
                from: path("/w/a.rs"),
                to: path("/w/sub/a.rs"),
            },
            FileOp::Copy {
                from: path("/w/b.rs"),
                to: path("/w/sub/b (1).rs"),
            },
        ]
    );
    assert_eq!(editor.explorer_taken(), None);
    assert_eq!(explorer(&editor).marked_count(), 0);
    all_done(&mut editor, op, ops);
    assert_eq!(message(&editor), Some("copied 2, b.rs as b (1).rs"));
}

#[test]
fn one_taken_name_in_use_opens_the_suggestion_to_edit() {
    let mut editor = on();
    open_at(&mut editor, &["a.rs", "a (1).rs"]);
    keys(&mut editor, "y p");
    assert_eq!(asked(&mut editor), []);
    let edit = explorer(&editor)
        .edit_row()
        .map(|edit| (edit.text.to_owned(), edit.inserted));
    assert_eq!(edit, Some(("a (2).rs".to_owned(), true)));
    keys(&mut editor, "ret");
    let (_, ops) = batch(&mut editor);
    assert_eq!(
        ops,
        [FileOp::Copy {
            from: path("/w/a.rs"),
            to: path("/w/a (2).rs"),
        }]
    );
}

#[test]
fn a_move_into_its_own_directory_or_itself_is_refused() {
    let mut editor = on();
    open_at(&mut editor, &["src/", "a.rs"]);
    keys(&mut editor, "j x p");
    assert_eq!(asked(&mut editor), []);
    assert_eq!(message(&editor), Some("a.rs is already here"));
    keys(&mut editor, "g g x l");
    answer(&mut editor, &["b.rs"]);
    keys(&mut editor, "p");
    let renames = asked(&mut editor);
    assert_eq!(renames, []);
    assert_eq!(message(&editor), Some("cannot put src inside itself"));
}

#[test]
fn esc_leaves_the_edit_then_the_filter_then_marks_then_closes() {
    let mut editor = on();
    open_at(&mut editor, &["a.rs", "b.rs"]);
    keys(&mut editor, "space y a");
    keys(&mut editor, "esc");
    assert_eq!(explorer(&editor).mode(), ExplorerMode::Rows);
    assert_eq!(editor.explorer_taken(), Some((1, true)));
    keys(&mut editor, "esc");
    assert_eq!(editor.explorer_taken(), None);
    assert_eq!(explorer(&editor).marked_count(), 0);
    keys(&mut editor, "esc");
    assert!(editor.explorer().is_none());
}

#[test]
fn a_alt_marks_every_row_and_again_none() {
    let mut editor = on();
    open_at(&mut editor, &["a.rs", "b.rs", "c.rs"]);
    keys(&mut editor, "A-a");
    assert_eq!(explorer(&editor).marked_count(), 3);
    keys(&mut editor, "A-a");
    assert_eq!(explorer(&editor).marked_count(), 0);
}

/// `mod a` in lib.rs renamed to `mod b`.
fn lib_edit() -> WorkspaceEdit {
    WorkspaceEdit {
        token: None,
        encoding: Encoding::Utf8,
        files: vec![FileEdit {
            path: path("/w/lib.rs"),
            edits: vec![LspEdit {
                start: LineCol::new(0, 4),
                end: LineCol::new(0, 5),
                text: "b".to_owned(),
            }],
        }],
    }
}

#[test]
fn server_edits_land_before_the_move_and_are_counted() {
    let mut editor = on();
    let lib = open(&mut editor, "/w/lib.rs", "mod a;\n");
    open_at(&mut editor, &["a.rs", "lib.rs"]);
    keys(&mut editor, "R C-u b . r s ret");
    let (op, ops) = renamed(&mut editor, vec![lib_edit()]);
    let text = editor.document(lib).map(|doc| doc.text().to_string());
    assert_eq!(text.ok().as_deref(), Some("mod b;\n"));
    all_done(&mut editor, op, ops);
    assert_eq!(
        message(&editor),
        Some("renamed a.rs to b.rs, 1 file updated")
    );
}

#[test]
fn one_batch_runs_at_a_time() {
    let mut editor = on();
    open_at(&mut editor, &["a.rs"]);
    keys(&mut editor, "a x ret");
    batch(&mut editor);
    keys(&mut editor, "a");
    assert_eq!(message(&editor), Some("another file operation is running"));
    assert_eq!(explorer(&editor).mode(), ExplorerMode::Rows);
}

#[test]
fn a_failed_batch_says_what_was_done() {
    let mut editor = on();
    open_at(&mut editor, &["sub/", "a", "b", "c"]);
    keys(&mut editor, "j space space space x g g l");
    answer(&mut editor, &[]);
    keys(&mut editor, "p");
    let (op, ops) = renamed(&mut editor, Vec::new());
    editor.file_ops_done(
        op,
        FileOpsOutcome {
            done: ops[..2].to_vec(),
            skipped: Vec::new(),
            failed: Some(FileOpFailure::new("permission denied")),
        },
    );
    assert_eq!(
        message(&editor),
        Some("moved 2 of 3; cannot move c: permission denied")
    );
}

/// The names of the marked rows.
fn marked(editor: &Editor) -> Vec<String> {
    let explorer = explorer(editor);
    names(editor)
        .into_iter()
        .enumerate()
        .filter(|&(n, _)| {
            explorer
                .item_of(n)
                .is_some_and(|item| explorer.is_marked(item))
        })
        .map(|(_, name)| name)
        .collect()
}

#[test]
fn rows_a_batch_failed_on_stay_marked_and_the_done_ones_do_not() {
    let mut editor = on();
    open_at(&mut editor, &["a.rs", "b.rs", "c.rs"]);
    keys(&mut editor, "space space");
    assert_eq!(marked(&editor), ["a.rs", "b.rs"]);
    keys(&mut editor, "d y");
    let (op, ops) = batch(&mut editor);
    editor.file_ops_done(
        op,
        FileOpsOutcome {
            done: ops[..1].to_vec(),
            skipped: Vec::new(),
            failed: Some(FileOpFailure::new("permission denied")),
        },
    );
    answer(&mut editor, &["b.rs", "c.rs"]);
    assert_eq!(marked(&editor), ["b.rs"]);
    assert_eq!(explorer(&editor).marked_count(), 1);
}

#[test]
fn move_and_copy_resolve_relative_paths_and_directories() {
    let mut editor = editor();
    open(&mut editor, "/w/src/a.rs", "a");
    editor
        .run_typed("explorer-move ../lib/", Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    let requests = asked(&mut editor);
    let [Request::File(FileRequest::ResolveFileOps { op, ops })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    assert_eq!(
        ops,
        &[FileOp::Move {
            from: path("/w/src/a.rs"),
            to: path("/lib/a.rs"),
        }]
    );
    editor.file_ops_done(*op, FileOpsOutcome::default());
    editor
        .run_typed("explorer-copy src/b.rs", Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    let requests = asked(&mut editor);
    let [Request::File(FileRequest::ResolveFileOps { ops, .. })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    assert_eq!(
        ops,
        &[FileOp::Copy {
            from: path("/w/src/a.rs"),
            to: path("/w/src/b.rs"),
        }]
    );
}

#[test]
fn new_makes_the_file_and_opens_it() {
    let mut editor = editor();
    editor
        .run_typed("explorer-new notes/today.md", Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    let (op, ops) = batch(&mut editor);
    assert_eq!(
        ops,
        [FileOp::Create {
            path: path("/w/notes/today.md"),
            dir: false,
        }]
    );
    all_done(&mut editor, op, ops);
    let opened: Vec<Request> = editor
        .take_requests()
        .into_iter()
        .filter(|request| matches!(request, Request::File(FileRequest::Open { .. })))
        .collect();
    assert!(
        matches!(opened.as_slice(), [Request::File(FileRequest::Open { path: opened, .. })] if *opened == path("/w/notes/today.md")),
        "{opened:?}"
    );
}

#[test]
fn delete_asks_in_the_minibuffer_and_a_scratch_has_no_file() {
    let mut editor = editor();
    editor
        .run_typed("explorer-delete", Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(message(&editor), Some("no file name"));
    open(&mut editor, "/w/a.rs", "a");
    editor
        .run_typed("explorer-delete", Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    let prompt = editor.prompt().map(|prompt: &Prompt| prompt.kind().clone());
    assert_eq!(prompt, Some(PromptKind::FileQuestion));
    keys(&mut editor, "y");
    let (_, ops) = batch(&mut editor);
    assert_eq!(
        ops,
        [FileOp::Trash {
            path: path("/w/a.rs")
        }]
    );
}

#[test]
fn a_new_file_in_a_new_directory_selects_the_directory() {
    let mut editor = on();
    open_at(&mut editor, &["a.rs"]);
    keys(&mut editor, "a x / y . r s ret");
    let (op, ops) = batch(&mut editor);
    all_done(&mut editor, op, ops);
    answer(&mut editor, &["a.rs", "x/"]);
    assert_eq!(selected_name(&editor).as_deref(), Some("x"));
}

#[test]
fn the_label_and_the_question_are_those_of_the_batch() {
    let mut editor = on();
    open_at(&mut editor, &["a.rs"]);
    assert_eq!(editor.file_question(), None);
    assert_eq!(editor.file_ops_label(), None);
    keys(&mut editor, "d");
    assert_eq!(editor.file_question(), Some("trash a.rs?  y / n"));
    keys(&mut editor, "y");
    assert_eq!(editor.file_question(), None);
    let (op, _) = batch(&mut editor);
    assert_eq!(
        editor.file_ops_label(),
        Some((op, "trashing a.rs".to_owned()))
    );
}

#[test]
fn only_the_batch_being_resolved_takes_its_paths() {
    let mut editor = editor();
    open(&mut editor, "/w/a.rs", "a");
    editor
        .run_typed("explorer-copy b.rs", Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    let requests = asked(&mut editor);
    let [Request::File(FileRequest::ResolveFileOps { op, ops })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    editor.file_ops_resolved(op + 1, ops.clone());
    assert_eq!(asked(&mut editor), []);
    editor.file_ops_resolved(*op, ops.clone());
    assert_eq!(batch(&mut editor), (*op, ops.clone()));
    editor.file_ops_resolved(*op, ops.clone());
    assert_eq!(asked(&mut editor), []);
}

#[test]
fn a_trash_that_fails_for_another_reason_asks_nothing() {
    let mut editor = on();
    open_at(&mut editor, &["a.rs"]);
    keys(&mut editor, "d y");
    let (op, _) = batch(&mut editor);
    editor.file_ops_done(
        op,
        FileOpsOutcome {
            failed: Some(FileOpFailure::new("permission denied")),
            ..FileOpsOutcome::default()
        },
    );
    assert_eq!(editor.file_question(), None);
    assert_eq!(
        message(&editor),
        Some("cannot trash a.rs: permission denied")
    );
}

#[test]
fn special_files_a_copy_left_out_are_counted() {
    for (skipped, said) in [
        (vec!["s"], "skipped 1 special file: s"),
        (vec!["s", "t"], "skipped 2 special files: s, t"),
    ] {
        let mut editor = on();
        open_at(&mut editor, &["sub/", "dir/"]);
        keys(&mut editor, "j y g g l");
        answer(&mut editor, &[]);
        keys(&mut editor, "p");
        let (op, ops) = batch(&mut editor);
        editor.file_ops_done(
            op,
            FileOpsOutcome {
                done: ops,
                skipped: skipped
                    .iter()
                    .map(|name| path("/w/dir").join(name))
                    .collect(),
                failed: None,
            },
        );
        assert_eq!(
            message(&editor),
            Some(format!("copied dir to sub/dir; {said}").as_str())
        );
    }
}

#[test]
fn a_tilde_alone_is_the_home_directory() {
    let mut editor = on();
    open(&mut editor, "/w/a.rs", "a");
    for (typed, to) in [("~", "/home/u"), ("~/b.rs", "/home/u/b.rs")] {
        editor
            .run_typed(&format!("explorer-copy {typed}"), Instant::now())
            .unwrap_or_else(|err| panic!("{err}"));
        let requests = asked(&mut editor);
        let [Request::File(FileRequest::ResolveFileOps { op, ops })] = requests.as_slice() else {
            panic!("{requests:?}");
        };
        let target = ops.first().map(|op| op.target().as_os_str().to_owned());
        assert_eq!(target.as_deref(), Some(to.as_ref()));
        editor.file_ops_done(*op, FileOpsOutcome::default());
    }
}

#[test]
fn the_first_pasted_entry_is_selected() {
    let mut editor = on();
    open_at(&mut editor, &["sub/", "b.rs", "c.rs"]);
    keys(&mut editor, "j space space y g g l");
    answer(&mut editor, &["a.rs"]);
    keys(&mut editor, "p");
    let (op, ops) = batch(&mut editor);
    all_done(&mut editor, op, ops);
    answer(&mut editor, &["a.rs", "b.rs", "c.rs"]);
    assert_eq!(selected_name(&editor).as_deref(), Some("b.rs"));
}

#[test]
fn server_edits_are_taken_once_and_for_their_batch_only() {
    let mut editor = on();
    open_at(&mut editor, &["a.rs"]);
    keys(&mut editor, "R C-u b . r s ret");
    let requests = asked(&mut editor);
    let [Request::Lsp(LspRequest::WillRenameFiles { op, .. })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    editor.will_rename_result(op + 1, Vec::new());
    assert_eq!(asked(&mut editor), []);
    editor.will_rename_result(*op, Vec::new());
    assert_eq!(batch(&mut editor).0, *op);
    editor.will_rename_result(*op, Vec::new());
    assert_eq!(asked(&mut editor), []);
}

#[test]
fn only_a_copy_of_a_modified_file_says_to_save_first() {
    let said = |command: &str, modified: bool| {
        let mut editor = editor();
        open(&mut editor, "/w/a.rs", "a");
        if modified {
            keys(&mut editor, "i x esc");
        }
        editor
            .run_typed(command, Instant::now())
            .unwrap_or_else(|err| panic!("{err}"));
        let requests = asked(&mut editor);
        let [Request::File(FileRequest::ResolveFileOps { op, ops })] = requests.as_slice() else {
            panic!("{requests:?}");
        };
        editor.file_ops_resolved(*op, ops.clone());
        if command.starts_with("explorer-move") {
            renamed(&mut editor, Vec::new());
        }
        all_done(&mut editor, *op, ops.clone());
        message(&editor).map(str::to_owned)
    };
    for (command, modified, expected) in [
        ("explorer-copy b.rs", false, "copied a.rs to b.rs"),
        (
            "explorer-copy b.rs",
            true,
            "copied a.rs to b.rs, saving first is needed to copy the changes",
        ),
        ("explorer-move b.rs", false, "moved a.rs to b.rs"),
        ("explorer-move b.rs", true, "moved a.rs to b.rs"),
    ] {
        assert_eq!(
            said(command, modified).as_deref(),
            Some(expected),
            "{command}, modified: {modified}"
        );
    }
}

#[test]
fn one_operation_done_of_two_is_counted() {
    let mut editor = on();
    open_at(&mut editor, &["sub/", "a.rs", "b.rs"]);
    keys(&mut editor, "j space space y g g l");
    answer(&mut editor, &[]);
    keys(&mut editor, "p");
    let (op, ops) = batch(&mut editor);
    all_done(&mut editor, op, ops[..1].to_vec());
    assert_eq!(message(&editor), Some("copied 1"));
}

#[test]
fn a_rename_that_fails_says_nothing_of_the_files_updated() {
    let mut editor = on();
    open(&mut editor, "/w/lib.rs", "mod a;\n");
    open_at(&mut editor, &["a.rs", "lib.rs"]);
    keys(&mut editor, "R C-u b . r s ret");
    let (op, _) = renamed(&mut editor, vec![lib_edit()]);
    editor.file_ops_done(
        op,
        FileOpsOutcome {
            failed: Some(FileOpFailure::new("permission denied")),
            ..FileOpsOutcome::default()
        },
    );
    assert_eq!(
        message(&editor),
        Some("cannot rename a.rs: permission denied")
    );
}
