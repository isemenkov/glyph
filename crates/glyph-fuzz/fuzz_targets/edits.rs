use glyph_core::Edit;
use libfuzzer_sys::arbitrary::{Result, Unstructured};

/// One to four edits of a text of `len` chars, in order and apart.
pub(crate) fn edits(u: &mut Unstructured<'_>, len: usize) -> Result<Vec<Edit>> {
    let mut edits = Vec::new();
    let mut pos = 0;
    for _ in 0..u.int_in_range(1..=4)? {
        let from = u.int_in_range(pos..=len)?;
        let to = u.int_in_range(from..=len)?;
        edits.push(Edit::replace(from, to, u.arbitrary::<&str>()?));
        pos = to;
    }
    Ok(edits)
}
