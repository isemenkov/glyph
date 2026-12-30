#![no_main]

mod chunks;

use std::path::Path;

use glyph_git::{
    IdReader, LogReader, StatusReader, SyncOutput, blame_failure, classify, operation_error,
    parse_author, parse_blame, parse_check, parse_comment_char, parse_commit_files, parse_discover,
    parse_entries, parse_hash, parse_hash_text, parse_head, parse_head_state, parse_history,
    parse_ids, parse_lost_commits, parse_messages, parse_patch, parse_paths, parse_progress,
    parse_raw_commits, parse_ref_list, parse_refs, parse_remotes, parse_show, parse_sign,
    parse_staged, parse_stashes, parse_status, parse_tree_entries, parse_untracked, parse_upstream,
    skipped, switch_error,
};
use libfuzzer_sys::fuzz_target;

const PATH: &str = "src/main.rs";

type Parser = fn(&[u8]);

const PARSERS: &[Parser] = &[
    |out| drop(parse_author(out)),
    |out| drop(parse_blame(out)),
    |out| {
        let lines = out.split(|&byte| byte == b'\n').count() - 1;
        drop(parse_check(out, lines));
    },
    |out| drop(parse_comment_char(out)),
    |out| drop(parse_commit_files(out)),
    |out| drop(parse_discover(Path::new("/work"), out)),
    |out| drop(parse_entries(out, Path::new(PATH))),
    |out| {
        let _ = parse_hash(out);
        let _ = parse_head(out);
        let _ = parse_lost_commits(out);
        let _ = parse_sign(out);
        drop(parse_hash_text(out));
        drop(parse_ids(out));
    },
    |out| {
        let (branch, short) = out.split_at(out.len() / 2);
        drop(parse_head_state(Some(branch), Some(short)));
        drop(parse_head_state(None, Some(out)));
    },
    |out| drop(parse_history(out)),
    |out| drop(parse_messages(out)),
    |out| drop(parse_patch(out)),
    |out| drop(parse_paths(out)),
    |out| {
        let commits = out.split(|&byte| byte == 0).count() - 1;
        drop(parse_raw_commits(out, commits));
    },
    |out| drop(parse_ref_list(out)),
    |out| drop(parse_remotes(out)),
    |out| drop(parse_show(out)),
    |out| drop(parse_staged(out)),
    |out| drop(parse_stashes(out)),
    |out| drop(parse_status(out)),
    |out| {
        drop(parse_tree_entries(out));
        drop(parse_untracked(out));
        drop(skipped(out));
    },
    |out| drop(parse_upstream(out, "main")),
    |out| {
        let text = String::from_utf8_lossy(out);
        drop(parse_refs(&text));
        drop(parse_progress(&text));
    },
    |out| {
        drop(classify(out));
        drop(blame_failure(out));
        drop(operation_error(out));
        drop(switch_error(out));
    },
    log,
    ids,
    status,
    sync,
];

fuzz_target!(|data: &[u8]| {
    if let Some((&parser, out)) = data.split_first() {
        PARSERS[usize::from(parser) % PARSERS.len()](out);
    }
});

/// The same commits whether the output comes whole or in reads.
fn log(data: &[u8]) {
    let Some((stream, reads)) = chunks::split(data) else {
        return;
    };
    let mut whole = LogReader::new();
    let mut commits = whole.feed(stream);
    commits.extend(whole.finish());
    let mut parts = LogReader::new();
    let mut found: Vec<_> = reads.flat_map(|chunk| parts.feed(chunk)).collect();
    found.extend(parts.finish());
    assert_eq!(found, commits);
    assert_eq!(parts.skipped(), whole.skipped());
}

fn ids(data: &[u8]) {
    let Some((stream, reads)) = chunks::split(data) else {
        return;
    };
    let mut whole = IdReader::new();
    let mut ids = whole.feed(stream);
    ids.extend(whole.finish());
    let mut parts = IdReader::new();
    let mut found: Vec<_> = reads.flat_map(|chunk| parts.feed(chunk)).collect();
    found.extend(parts.finish());
    assert_eq!(found, ids);
}

fn status(data: &[u8]) {
    let Some((_, reads)) = chunks::split(data) else {
        return;
    };
    let mut reader = StatusReader::default();
    for chunk in reads {
        if reader.push(chunk).is_none() {
            return;
        }
    }
    let _ = reader.finish();
}

fn sync(data: &[u8]) {
    let Some((_, reads)) = chunks::split(data) else {
        return;
    };
    let mut output = SyncOutput::default();
    for chunk in reads {
        let _ = output.feed(chunk);
    }
    output.finish();
    let _ = output.error_line();
}
