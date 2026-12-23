#![no_main]

mod chunks;

use glyph_remote::{
    Framer, MAX_PACKET, decode_init, decode_reply, decode_request, decode_version, encode_reply,
    encode_request, parse_limits,
};
use libfuzzer_sys::fuzz_target;

/// The length that starts a packet, which the decoders do not take.
const LENGTH: usize = 4;

fuzz_target!(|data: &[u8]| {
    decode(data);
    let Some((_, reads)) = chunks::split(data) else {
        return;
    };
    let mut framer = Framer::new();
    for chunk in reads {
        framer.feed(chunk);
        loop {
            match framer.next_packet() {
                Ok(Some(payload)) => {
                    assert!(payload.len() <= MAX_PACKET);
                    decode(&payload);
                }
                Ok(None) => break,
                Err(_) => return,
            }
        }
    }
});

fn decode(payload: &[u8]) {
    let _ = decode_init(payload);
    let _ = decode_version(payload);
    let _ = parse_limits(payload);
    if let Ok((id, request)) = decode_request(payload) {
        let packet = encode_request(id, &request);
        assert_eq!(decode_request(&packet[LENGTH..]), Ok((id, request)));
    }
    if let Ok((id, reply)) = decode_reply(payload) {
        let packet = encode_reply(id, &reply);
        assert_eq!(decode_reply(&packet[LENGTH..]), Ok((id, reply)));
    }
}
