use glyph_core::Rope;
use glyph_syntax::{Grammar, Tree};

use crate::document::DocumentId;
use crate::git::diff::ChangesBase;

/// What the tree-sitter workers parse and read off a tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyntaxRequest {
    /// A parse of `text`, the document's text at `version`, reusing
    /// `old`, the document's tree edited to that text; the answer goes
    /// to `Editor::parse_result`.
    Parse {
        document: DocumentId,
        version: u64,
        grammar: Grammar,
        text: Rope,
        old: Option<Tree>,
    },
    /// Parse `text`, the document's `side` text at base `generation`,
    /// for the old lines of the inline changes; the answer goes to
    /// `Editor::base_parse_result`.
    ParseBase {
        document: DocumentId,
        side: ChangesBase,
        generation: u64,
        grammar: Grammar,
        text: Rope,
    },
    /// The outline of `text` from `tree`, the document's tree as it is,
    /// edited to the text when not parsed again yet; the answer goes to
    /// `Editor::syntax_symbols_result` with `seq`.
    SyntaxSymbols {
        document: DocumentId,
        seq: u64,
        grammar: Grammar,
        tree: Tree,
        text: Rope,
    },
}
