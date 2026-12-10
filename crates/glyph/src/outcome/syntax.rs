use crate::parse::ParseDone;

/// Parses and what was read off a tree.
#[derive(Debug)]
pub(crate) enum SyntaxOutcome {
    Parsed(ParseDone),
    /// The outline of a document's tree, for `SyntaxRequest::SyntaxSymbols`.
    Symbols {
        seq: u64,
        symbols: Vec<glyph_syntax::SyntaxSymbol>,
    },
}
