#![no_main]

mod edits;

use glyph_core::{ChangeSet, Rope};
use glyph_syntax::{
    Changed, GRAMMARS, Syntax, code_blocks, highlights, indent_for_newline, input_edits, parse,
    symbols,
};
use libfuzzer_sys::arbitrary::{Result, Unstructured};
use libfuzzer_sys::fuzz_target;

const STEPS: usize = 8;

fuzz_target!(|data: &[u8]| {
    let _ = run(&mut Unstructured::new(data));
});

fn run(u: &mut Unstructured<'_>) -> Result<()> {
    let grammar = *u.choose(&GRAMMARS)?;
    let mut text = Rope::from_str(u.arbitrary()?);
    let mut syntax = Syntax::new(grammar);
    let Some(tree) = parse(grammar, &text, None) else {
        return Ok(());
    };
    syntax.set_tree(tree);
    read(&syntax, &text);
    for _ in 0..STEPS {
        if u.is_empty() {
            break;
        }
        let edits = edits::edits(u, text.len_chars())?;
        let changes = ChangeSet::from_edits(text.len_chars(), edits)
            .unwrap_or_else(|error| panic!("{error}"));
        let edits = input_edits(&changes, &text, syntax.tree());
        changes
            .apply(&mut text)
            .unwrap_or_else(|error| panic!("{error}"));
        syntax.edit(&edits);
        read(&syntax, &text);
        let Some(tree) = parse(grammar, &text, syntax.tree()) else {
            return Ok(());
        };
        if let Some(old) = syntax.tree() {
            let differs = Changed::between(old, &tree, &text);
            for range in differs.syntax.iter().chain(&differs.highlights) {
                assert!(range.start <= range.end);
            }
        }
        syntax.set_tree(tree);
        read(&syntax, &text);
    }
    Ok(())
}

/// What the editor reads of a tree, also of one an edit moved.
fn read(syntax: &Syntax, text: &Rope) {
    let len = text.len_bytes();
    for span in highlights(syntax, text, 0..len) {
        assert!(span.bytes.start <= span.bytes.end && span.bytes.end <= len);
    }
    let _ = code_blocks(syntax, text, 0..len);
    let _ = indent_for_newline(syntax, text, len);
    if let Some(tree) = syntax.tree() {
        let _ = symbols(syntax.grammar(), tree, text);
    }
}
