//! The candidate of change 305 answers as the product's `keep_breaks`.

#[path = "../benches/edit_breaks/mod.rs"]
mod edit_breaks;

use edit_breaks::joins_breaks;
use glyph_core::change::keep_breaks;
use glyph_core::{ChangeSet, Edit, Rope};

const PIECES: [&str; 5] = ["a", "\r", "\n", "\r\n", "b"];
const INSERTED: [&str; 9] = ["", "x", "\n", "\r", "\r\n", "\na", "a\r", "\n\r", "\r\nb"];

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n as u64).unwrap_or_default()
    }
}

#[test]
fn joined_breaks_are_found_without_applying_the_edit() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut joined = 0;
    for _ in 0..50_000 {
        let text: String = (0..rng.below(12)).map(|_| PIECES[rng.below(5)]).collect();
        let text = Rope::from_str(&text);
        let len = text.len_chars();
        let mut edits = Vec::new();
        let mut at = 0;
        for _ in 0..=rng.below(3) {
            let from = at + rng.below(len - at + 1);
            let to = from + rng.below((len - from).min(3) + 1);
            edits.push(Edit::replace(from, to, INSERTED[rng.below(9)]));
            at = to;
        }
        let changes = ChangeSet::from_edits(len, edits).expect("sorted edits");
        let fix = keep_breaks(&text, &changes, "\n").expect("a change of this text");
        joined += usize::from(!fix.is_identity());
        assert_eq!(
            joins_breaks(&text, &changes),
            !fix.is_identity(),
            "{text:?} {changes:?}"
        );
    }
    assert!(joined > 1_000, "{joined} edits joined breaks");
}
