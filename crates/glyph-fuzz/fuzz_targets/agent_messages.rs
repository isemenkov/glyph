#![no_main]

mod chunks;

use glyph_agent::Reader;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((stream, reads)) = chunks::split(data) else {
        return;
    };
    let mut reader = Reader::new();
    let mut events: Vec<_> = reads.flat_map(|chunk| reader.feed(chunk)).collect();
    events.extend(reader.finish());

    let mut reader = Reader::new();
    let mut whole = reader.feed(stream);
    whole.extend(reader.finish());
    assert_eq!(events, whole);
});
