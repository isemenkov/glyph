#![no_main]

mod chunks;

use glyph_lsp::{Framer, MAX_BODY, frame};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((stream, reads)) = chunks::split(data) else {
        return;
    };
    let mut framer = Framer::new();
    for body in reads.flat_map(|chunk| framer.feed(chunk)).flatten() {
        assert!(body.len() <= MAX_BODY);
    }

    let Some((_, reads)) = chunks::split(data) else {
        return;
    };
    let framed = frame(stream);
    let mut framer = Framer::new();
    let mut from = 0;
    let mut bodies = Vec::new();
    for size in reads.map(<[u8]>::len).chain([framed.len()]) {
        let to = (from + size).min(framed.len());
        bodies.extend(framer.feed(&framed[from..to]));
        from = to;
    }
    assert_eq!(bodies, [Ok(stream.to_vec())]);
});
