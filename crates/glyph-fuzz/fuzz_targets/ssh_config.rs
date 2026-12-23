#![no_main]

use glyph_remote::ssh_config::parse;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    for host in parse(text).hosts {
        assert!(!host.contains(['*', '?']) && !host.starts_with('!'));
    }
});
