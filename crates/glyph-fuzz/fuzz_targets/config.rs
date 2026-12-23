#![no_main]

use std::path::Path;

use glyph_config::{Key, KeySequence, Languages, ThemeFile, UserConfig, keymap, snippets};
use glyph_syntax::GRAMMARS;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&parser, source)) = data.split_first() else {
        return;
    };
    let Ok(source) = std::str::from_utf8(source) else {
        return;
    };
    let file = Path::new("fuzz.toml");
    match parser % 6 {
        0 => drop(UserConfig::parse(source, file)),
        1 => drop(keymap::parse(source, file)),
        2 => drop(ThemeFile::parse(source, file)),
        3 => {
            let grammars = GRAMMARS.map(glyph_syntax::Grammar::name);
            drop(Languages::parse(source, file, &grammars));
        }
        4 => keys(source),
        _ => drop(snippets::parse(source, Path::new("rust.json"), &|_| Ok(()))),
    }
});

/// A key that parses is spelled so that it parses to itself.
fn keys(source: &str) {
    if let Ok(key) = Key::parse(source) {
        assert_eq!(Key::parse(&key.to_string()), Ok(key));
    }
    if let Ok(keys) = KeySequence::parse(source) {
        assert_eq!(KeySequence::parse(&keys.to_string()), Ok(keys));
    }
}
