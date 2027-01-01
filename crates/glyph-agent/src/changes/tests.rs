use proptest::prelude::*;
use serde_json::json;

use super::*;
use crate::event::{Event, ToolResult};
use crate::history::{History, Past};
use crate::incoming::Reader;

const SHELL: &str = include_str!("../../tests/fixtures/shell-changes.out.jsonl");
const SHELL_FAILED: &str = include_str!("../../tests/fixtures/shell-changes-failed.out.jsonl");
const EDIT: &str = include_str!("../../tests/fixtures/edit-whole.out.jsonl");
const PLAN: &str = include_str!("../../tests/fixtures/plan-auto.out.jsonl");

fn results(stream: &str) -> Vec<ToolResult> {
    let events = Reader::new().feed(stream.as_bytes()).into_iter();
    events
        .filter_map(|event| match event {
            Event::ToolResult(result) => Some(result),
            _ => None,
        })
        .collect()
}

fn message(report: &Value, more: &Value) -> Value {
    let mut message = json!({
        "type": "user",
        "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "a", "content": "text"},
        ]},
        "tool_use_result": report,
    });
    for (name, value) in more.as_object().into_iter().flatten() {
        message[name] = value.clone();
    }
    message
}

fn changes_with(report: &Value, more: &Value) -> Option<Changes> {
    let mut results = results(&format!("{}\n", message(report, more)));
    assert_eq!(results.len(), 1, "{results:?}");
    let result = results.remove(0);
    assert_eq!(result.text, "text");
    result.changes
}

fn changes(report: &Value) -> Option<Changes> {
    changes_with(report, &json!({}))
}

/// What a command reports that changed one line of `/w/x`, with `more`.
fn of_a_command(more: &Value) -> Value {
    let mut diff = json!({
        "files": [{"filePath": "/w/x", "hunks": [
            {"oldStart": 4, "oldLines": 1, "newStart": 5, "newLines": 1, "lines": ["-a", "+b"]},
        ]}],
        "moreFiles": 0,
        "screened": false,
    });
    for (name, value) in more.as_object().into_iter().flatten() {
        diff[name] = value.clone();
    }
    json!({"stdout": "", "bashEditDiff": diff})
}

fn same(text: &str) -> ChangedLine {
    ChangedLine::Same(text.to_owned())
}

fn added(text: &str) -> ChangedLine {
    ChangedLine::Added(text.to_owned())
}

fn removed(text: &str) -> ChangedLine {
    ChangedLine::Removed(text.to_owned())
}

fn file(path: &str, fate: Fate, old: usize, new: usize, lines: Vec<ChangedLine>) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        fate,
        pieces: vec![Piece { old, new, lines }],
    }
}

fn all(files: Vec<ChangedFile>) -> Changes {
    Changes {
        files,
        more: 0,
        shown: true,
    }
}

#[test]
fn a_command_tells_the_files_it_changed_as_recorded() {
    let results = results(SHELL);
    let [changing, listing] = results.as_slice() else {
        panic!("{results:?}");
    };
    assert_eq!(changing.text, "");
    assert_eq!(
        changing.changes,
        Some(all(vec![
            file(
                "/work/colors/added.txt",
                Fate::Created,
                0,
                1,
                vec![added("new")]
            ),
            file(
                "/work/colors/colors.txt",
                Fate::Changed,
                1,
                1,
                vec![removed("blue"), added("green"), same("white"), same("red")],
            ),
            file(
                "/work/colors/gone.txt",
                Fate::Deleted,
                1,
                0,
                vec![removed("old")]
            ),
            file(
                "/work/colors/numbers.txt",
                Fate::Changed,
                1,
                1,
                vec![same("one"), same("two"), added("three")],
            ),
        ]))
    );
    assert_eq!(listing.changes, None);
    assert_eq!(listing.text, "added.txt\ncolors.txt\nnumbers.txt");
}

#[test]
fn a_command_that_fails_tells_no_changes_as_recorded() {
    let results = results(SHELL_FAILED);
    let [result] = results.as_slice() else {
        panic!("{results:?}");
    };
    assert!(result.failed);
    assert_eq!(result.text, "Exit code 3\nbroken");
    assert_eq!(result.changes, None);
}

#[test]
fn edits_and_new_files_tell_their_lines_as_recorded() {
    let told: Vec<Option<Changes>> = results(EDIT).into_iter().map(|r| r.changes).collect();
    let lines = vec![removed("blue"), added("green"), same("white")];
    let edited = file("/work/colors/colors.txt", Fate::Changed, 1, 1, lines);
    assert_eq!(told, [None, Some(all(vec![edited]))]);
    let first = results(PLAN).into_iter().next().and_then(|r| r.changes);
    let Some(Changes { files, .. }) = first else {
        panic!("the plan has no file");
    };
    assert_eq!(files[0].fate, Fate::Created);
    assert_eq!((files[0].pieces[0].old, files[0].pieces[0].new), (0, 1));
    assert_eq!(files[0].pieces[0].lines.len(), 3);
}

#[test]
fn a_kept_conversation_tells_the_same() {
    let report = of_a_command(&json!({}));
    let live = message(&report, &json!({}));
    let mut kept = message(&Value::Null, &json!({"toolUseResult": report}));
    if let Some(kept) = kept.as_object_mut() {
        kept.remove("tool_use_result");
    }
    let live = results(&format!("{live}\n")).remove(0);
    assert!(live.changes.is_some());
    let past = History::new().line(kept.to_string().as_bytes());
    assert_eq!(past, [Past::Said(Event::ToolResult(live))]);
}

#[test]
fn a_file_written_over_or_empty() {
    let write = |kind: &str, patch: &Value, content: &str| {
        changes(&json!({
            "type": kind, "filePath": "/w/x", "content": content, "structuredPatch": patch,
        }))
    };
    let patch = json!([{"oldStart": 1, "newStart": 1, "lines": ["-a", "+b", "\\ No newline"]}]);
    let lines = vec![removed("a"), added("b"), ChangedLine::NoBreak];
    assert_eq!(
        write("update", &patch, "b"),
        Some(all(vec![file("/w/x", Fate::Changed, 1, 1, lines)]))
    );
    assert_eq!(write("update", &json!([]), "b"), None);
    let empty = ChangedFile {
        path: "/w/x".to_owned(),
        fate: Fate::Created,
        pieces: Vec::new(),
    };
    assert_eq!(write("create", &json!([]), ""), Some(all(vec![empty])));
    let lines = vec![added("a\r"), added(""), added("b")];
    assert_eq!(
        write("create", &json!([]), "a\r\n\nb"),
        Some(all(vec![file("/w/x", Fate::Created, 0, 1, lines)]))
    );
}

#[test]
fn files_left_out_are_counted() {
    let told = changes(&of_a_command(&json!({"moreFiles": 7})));
    assert_eq!(told.map(|told| (told.files.len(), told.more)), Some((1, 7)));
    let told = changes(&of_a_command(&json!({"moreFiles": 7, "files": []})));
    assert_eq!(told.map(|told| (told.files.len(), told.more)), Some((0, 7)));
}

#[test]
fn lines_not_to_be_drawn_are_not_kept() {
    let meta = |mark: &str| json!({"tool_result_meta": [{"id": "a", mark: {"plugin": "p"}}]});
    for (diff, more) in [
        (json!({"screened": true}), json!({})),
        (json!({"screened": null}), json!({})),
        (json!({}), meta("rewritten_by_plugin")),
        (json!({}), meta("screened_by_plugin")),
    ] {
        let told = changes_with(&of_a_command(&diff), &more);
        let Some(told) = told else {
            panic!("{diff} {more}: nothing told");
        };
        assert!(!told.shown, "{diff} {more}");
        assert_eq!(told.files.len(), 1);
        assert_eq!(told.files[0].path, "/w/x");
        assert!(told.files[0].pieces.is_empty(), "{told:?}");
    }
    let edit = json!({
        "filePath": "/w/x",
        "structuredPatch": [{"oldStart": 1, "newStart": 1, "lines": ["+a"]}],
    });
    let told = changes_with(&edit, &meta("screened_by_plugin"));
    assert!(told.is_some_and(|told| !told.shown && told.files[0].pieces.is_empty()));
}

#[test]
fn a_text_that_names_a_mark_hides_nothing() {
    let hunk = json!({
        "oldStart": 1, "newStart": 1, "lines": ["+\"screened_by_plugin\": true"],
    });
    let files = json!({"files": [{"filePath": "/w/x", "hunks": [hunk]}]});
    assert!(changes(&of_a_command(&files)).is_some_and(|told| told.shown));
}

#[test]
fn a_report_of_another_shape_is_passed_over() {
    let with = |more: Value| of_a_command(&more);
    for report in [
        json!(null),
        json!("Error: Exit code 1"),
        json!([]),
        json!({"bashEditDiff": 7}),
        json!({"bashEditDiff": {}}),
        json!({"filePath": "/w/x"}),
        json!({"filePath": "/w/x", "structuredPatch": "x"}),
        json!({"type": "create", "filePath": "/w/x", "structuredPatch": []}),
        with(json!({"files": []})),
        with(json!({"files": [{"filePath": "/w/x"}]})),
        with(json!({"files": [{"filePath": "/w/x", "hunks": [{"oldStart": -1}]}]})),
        with(json!({"files": [{"filePath": "/w/x", "hunks": [
            {"oldStart": 1, "newStart": 1, "lines": ["?a"]},
        ]}]})),
        with(json!({"moreFiles": "x"})),
        with(json!({"screened": "no"})),
        with(json!({"unavailable": true})),
        with(json!({"unavailable": "too large"})),
    ] {
        assert_eq!(changes(&report), None, "{report}");
    }
    assert!(changes(&with(json!({"unavailable": false}))).is_some());
}

#[test]
fn a_report_for_several_results_belongs_to_none() {
    let mut message = message(&of_a_command(&json!({})), &json!({}));
    let block = message["message"]["content"][0].clone();
    message["message"]["content"] = json!([block, block]);
    let results = results(&format!("{message}\n"));
    assert_eq!(results.len(), 2);
    assert!(results.iter().all(|result| result.changes.is_none()));
}

fn any_json() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        "[-+ \\\\a]{0,4}".prop_map(Value::from),
    ];
    leaf.prop_recursive(5, 48, 4, |inner| {
        let name = prop::sample::select(vec![
            "bashEditDiff",
            "files",
            "filePath",
            "hunks",
            "lines",
            "oldStart",
            "newStart",
            "moreFiles",
            "screened",
            "unavailable",
            "structuredPatch",
            "type",
            "content",
        ]);
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::from),
            prop::collection::vec((name, inner), 0..6).prop_map(|fields| {
                let fields = fields.into_iter();
                Value::Object(
                    fields
                        .map(|(name, value)| (name.to_owned(), value))
                        .collect(),
                )
            }),
        ]
    })
}

proptest! {
    #[test]
    fn any_report_leaves_the_result(report in any_json()) {
        changes(&report);
        changes(&of_a_command(&report));
    }
}
