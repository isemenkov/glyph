#![no_main]

mod edits;

use glyph_core::change::keep_breaks;
use glyph_core::{Assoc, ChangeSet, Edit, Rope};
use libfuzzer_sys::arbitrary::{Result, Unstructured};
use libfuzzer_sys::fuzz_target;

const STEPS: usize = 32;

fuzz_target!(|data: &[u8]| {
    let _ = run(&mut Unstructured::new(data));
});

fn run(u: &mut Unstructured<'_>) -> Result<()> {
    let start: &str = u.arbitrary()?;
    let mut model = start.to_owned();
    let mut rope = Rope::from_str(start);
    let mut all = ChangeSet::identity(rope.len_chars());
    for _ in 0..STEPS {
        if u.is_empty() {
            break;
        }
        let edits = edits::edits(u, rope.len_chars())?;
        let before = rope.clone();
        let changes = ChangeSet::from_edits(before.len_chars(), edits.iter().cloned())
            .unwrap_or_else(|error| panic!("{error}"));
        changes
            .apply(&mut rope)
            .unwrap_or_else(|error| panic!("{error}"));
        model = edited(&model, &edits);
        assert_eq!(rope, model.as_str());
        assert_eq!(rope.len_chars(), changes.len_after());

        let mut undone = rope.clone();
        changes
            .invert(before.slice(..))
            .and_then(|inverse| inverse.apply(&mut undone))
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(undone, before);

        let at = u.int_in_range(0..=before.len_chars())?;
        let (low, high) = (
            changes.map_pos(at, Assoc::Before),
            changes.map_pos(at, Assoc::After),
        );
        assert!(low <= high && high <= changes.len_after());

        let kept = keep_breaks(&before, &changes, "\n").unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(kept.len_before(), changes.len_after());

        all = all
            .compose(&changes)
            .unwrap_or_else(|error| panic!("{error}"));
    }
    let mut composed = Rope::from_str(start);
    all.apply(&mut composed)
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(composed, rope);
    Ok(())
}

fn edited(text: &str, edits: &[Edit]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut pos = 0;
    for edit in edits {
        out.extend(&chars[pos..edit.from]);
        out.push_str(edit.text.as_deref().unwrap_or_default());
        pos = edit.to;
    }
    out.extend(&chars[pos..]);
    out
}
