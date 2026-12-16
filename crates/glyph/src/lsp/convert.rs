use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use glyph_config::Color;
use glyph_core::position::{Encoding, LineCol, clamped_char};
use glyph_core::{ChangeSet, Edit, Rope, RopeSlice, diff};
use glyph_editor::lsp::completion::{Source, TextEdit as ItemEdit};
use glyph_editor::lsp::signature::{Parameter, ParameterLabel, Signature, SignatureHelp};
use glyph_editor::lsp::symbols::SymbolNode;
use glyph_editor::{
    CompletionItem, CompletionTrigger, Diagnostic, Doc as PopupDoc, DocumentId,
    Location as NavLocation, SemanticToken, Severity, SignatureTrigger, TextChange, TokenKind,
};
use glyph_lsp::protocol::{self, CompletionTextEdit, Documentation};
use glyph_lsp::{Level, Markup, Position, PositionEncoding};

pub(super) fn completion_trigger(trigger: CompletionTrigger) -> glyph_lsp::CompletionTrigger {
    match trigger {
        CompletionTrigger::Invoked => glyph_lsp::CompletionTrigger::Invoked,
        CompletionTrigger::Character(c) => glyph_lsp::CompletionTrigger::Character(c),
        CompletionTrigger::Incomplete => glyph_lsp::CompletionTrigger::Incomplete,
    }
}

pub(super) fn signature_trigger(trigger: SignatureTrigger) -> glyph_lsp::SignatureTrigger {
    match trigger {
        SignatureTrigger::Invoked => glyph_lsp::SignatureTrigger::Invoked,
        SignatureTrigger::Character(c) => glyph_lsp::SignatureTrigger::Character(c),
        SignatureTrigger::ContentChange => glyph_lsp::SignatureTrigger::ContentChange,
    }
}

pub(super) const fn core_encoding(encoding: PositionEncoding) -> Encoding {
    match encoding {
        PositionEncoding::Utf8 => Encoding::Utf8,
        PositionEncoding::Utf16 => Encoding::Utf16,
        PositionEncoding::Utf32 => Encoding::Utf32,
    }
}

pub(super) const fn log_level(level: Level) -> log::Level {
    match level {
        Level::Error => log::Level::Error,
        Level::Warn => log::Level::Warn,
        Level::Info => log::Level::Info,
        Level::Debug => log::Level::Debug,
    }
}

pub(super) fn lsp_position(line: usize, col: usize) -> Position {
    Position::new(
        u32::try_from(line).unwrap_or(u32::MAX),
        u32::try_from(col).unwrap_or(u32::MAX),
    )
}

pub(super) fn lsp_change(change: TextChange) -> glyph_lsp::TextChange {
    glyph_lsp::TextChange {
        range: Some(glyph_lsp::Range {
            start: lsp_position(change.start.line, change.start.col),
            end: lsp_position(change.end.line, change.end.col),
        }),
        text: change.text,
    }
}

pub(super) fn lsp_range(start: LineCol, end: LineCol) -> glyph_lsp::Range {
    glyph_lsp::Range {
        start: lsp_position(start.line, start.col),
        end: lsp_position(end.line, end.col),
    }
}

pub(super) const fn line_col(pos: Position) -> LineCol {
    LineCol::new(pos.line as usize, pos.character as usize)
}

/// The char at an LSP position: a line past the end is the end of the
/// text, a column past the line's end its end, a column inside a char
/// that char's start.
pub(crate) fn char_at(text: RopeSlice<'_>, pos: Position, encoding: Encoding) -> usize {
    clamped_char(text, pos.line as usize, pos.character as usize, encoding)
}

/// Each color's start in chars of `text`.
pub(super) fn document_colors(
    text: RopeSlice<'_>,
    colors: &[protocol::ColorInformation],
    encoding: Encoding,
) -> Vec<(usize, Color)> {
    colors
        .iter()
        .map(|info| {
            let [r, g, b, a] = info.color;
            (
                char_at(text, info.range.start, encoding),
                Color::rgba(r, g, b, a),
            )
        })
        .collect()
}

/// A server's semantic tokens in chars of `text`, their kinds named by
/// `legend`; a token of a type the legend lacks is left out.
pub(super) fn semantic_tokens(
    text: RopeSlice<'_>,
    legend: &protocol::SemanticTokensLegend,
    tokens: &[protocol::SemanticToken],
    encoding: Encoding,
) -> Vec<SemanticToken> {
    let mut kinds: HashMap<(u32, u32), Option<Arc<TokenKind>>> = HashMap::new();
    tokens
        .iter()
        .filter_map(|token| {
            let kind = kinds
                .entry((token.kind, token.modifiers))
                .or_insert_with(|| {
                    let name = legend.token_types.get(token.kind as usize)?;
                    let modifiers = legend
                        .token_modifiers
                        .iter()
                        .take(32)
                        .enumerate()
                        .filter(|&(bit, _)| token.modifiers & (1 << bit) != 0)
                        .map(|(_, modifier)| modifier.as_str());
                    Some(Arc::new(TokenKind::new(name, modifiers)))
                })
                .clone()?;
            let at = |character| {
                char_at(
                    text,
                    Position {
                        line: token.line,
                        character,
                    },
                    encoding,
                )
            };
            Some(SemanticToken {
                start: at(token.start),
                end: at(token.start.saturating_add(token.length)),
                kind,
            })
        })
        .collect()
}

pub(super) fn nav_location(
    path: PathBuf,
    document: Option<DocumentId>,
    text: &Rope,
    range: glyph_lsp::Range,
    encoding: Encoding,
) -> NavLocation {
    NavLocation::from_units(
        path,
        document,
        text.slice(..),
        line_col(range.start),
        line_col(range.end),
        encoding,
    )
}

pub(super) fn doc_of(markup: Markup) -> PopupDoc {
    PopupDoc {
        markdown: markup.markdown,
        text: markup.text,
    }
}

pub(super) fn documentation(doc: &Documentation) -> PopupDoc {
    match doc {
        Documentation::Plain(text) => PopupDoc {
            markdown: false,
            text: text.clone(),
        },
        Documentation::Markup(content) => PopupDoc {
            markdown: content.kind != "plaintext",
            text: content.value.clone(),
        },
    }
}

fn item_edit(
    text: RopeSlice<'_>,
    range: glyph_lsp::Range,
    new: &str,
    encoding: Encoding,
) -> ItemEdit {
    ItemEdit {
        start: char_at(text, range.start, encoding),
        end: char_at(text, range.end, encoding),
        text: new.to_owned(),
    }
}

/// A completion item with its ranges in chars of `text`; an
/// `InsertReplaceEdit` gives its insert range.
pub(super) fn completion_item(
    text: RopeSlice<'_>,
    item: &protocol::CompletionItem,
    encoding: Encoding,
) -> CompletionItem {
    let part = |part: fn(&protocol::CompletionItemLabelDetails) -> Option<&String>| {
        item.label_details
            .as_ref()
            .and_then(part)
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
    };
    CompletionItem {
        source: Source::Server,
        label: item.label.clone(),
        kind: item.kind.and_then(|kind| u32::try_from(kind).ok()),
        label_detail: part(|details| details.detail.as_ref()),
        label_description: part(|details| details.description.as_ref()),
        detail: item.detail.clone(),
        documentation: item.documentation.as_ref().map(documentation),
        deprecated: item.deprecated == Some(true)
            || item.tags.as_ref().is_some_and(|tags| tags.contains(&1)),
        preselect: item.preselect == Some(true),
        sort_text: item.sort_text.clone(),
        filter_text: item.filter_text.clone(),
        insert_text: item.insert_text.clone(),
        snippet: item.insert_text_format == Some(2),
        edit: item.text_edit.as_ref().map(|edit| match edit {
            CompletionTextEdit::Edit(edit) => item_edit(text, edit.range, &edit.new_text, encoding),
            CompletionTextEdit::InsertReplace(edit) => {
                item_edit(text, edit.insert, &edit.new_text, encoding)
            }
        }),
        additional: item
            .additional_text_edits
            .iter()
            .flatten()
            .map(|edit| item_edit(text, edit.range, &edit.new_text, encoding))
            .collect(),
    }
}

pub(super) fn signature_help(help: &protocol::SignatureHelp) -> SignatureHelp {
    let index = |n: Option<u32>| n.map(|n| n as usize);
    SignatureHelp {
        signatures: help
            .signatures
            .iter()
            .map(|signature| Signature {
                label: signature.label.clone(),
                documentation: signature.documentation.as_ref().map(documentation),
                parameters: signature
                    .parameters
                    .iter()
                    .flatten()
                    .map(|parameter| Parameter {
                        label: match &parameter.label {
                            protocol::ParameterLabel::Text(text) => {
                                ParameterLabel::Text(text.clone())
                            }
                            protocol::ParameterLabel::Offsets([start, end]) => {
                                ParameterLabel::Offsets(*start, *end)
                            }
                        },
                        documentation: parameter.documentation.as_ref().map(documentation),
                    })
                    .collect(),
                active_parameter: index(signature.active_parameter),
            })
            .collect(),
        active_signature: index(help.active_signature),
        active_parameter: index(help.active_parameter),
    }
}

/// Formatting edits as a change from `text`: an edit of the whole text
/// is diffed against it, others applied as given.
pub(super) fn formatted(
    text: &Rope,
    edits: Vec<protocol::TextEdit>,
    encoding: Encoding,
) -> Result<ChangeSet, String> {
    let slice = text.slice(..);
    let mut converted: Vec<Edit> = edits
        .into_iter()
        .map(|edit| {
            let from = char_at(slice, edit.range.start, encoding);
            let to = char_at(slice, edit.range.end, encoding).max(from);
            Edit::replace(from, to, edit.new_text)
        })
        .collect();
    if let [whole] = converted.as_slice()
        && whole.from == 0
        && whole.to == text.len_chars()
    {
        return Ok(diff::diff(
            &text.to_string(),
            whole.text.as_deref().unwrap_or_default(),
        ));
    }
    converted.sort_by_key(|edit| edit.from);
    if converted.windows(2).any(|pair| pair[1].from < pair[0].to) {
        return Err("the language server sent overlapping edits".to_owned());
    }
    ChangeSet::from_edits(text.len_chars(), converted)
        .map_err(|_| "the language server sent overlapping edits".to_owned())
}

/// A server's symbol in chars of `text`, the text it was asked on.
pub(super) fn symbol_node(
    text: RopeSlice<'_>,
    symbol: protocol::DocumentSymbol,
    encoding: Encoding,
) -> SymbolNode {
    let chars = |range: glyph_lsp::Range| {
        let start = char_at(text, range.start, encoding);
        (start, char_at(text, range.end, encoding).max(start))
    };
    SymbolNode {
        deprecated: symbol.is_deprecated(),
        range: chars(symbol.range),
        selection: chars(symbol.selection_range),
        name: symbol.name,
        kind: symbol.kind,
        detail: symbol.detail,
        children: symbol
            .children
            .unwrap_or_default()
            .into_iter()
            .map(|child| symbol_node(text, child, encoding))
            .collect(),
    }
}

pub(super) fn diagnostic(
    text: RopeSlice<'_>,
    item: &glyph_lsp::Diagnostic,
    encoding: Encoding,
) -> Diagnostic {
    let severity = match item.severity {
        None | Some(glyph_lsp::Severity::Error) => Severity::Error,
        Some(glyph_lsp::Severity::Warning) => Severity::Warning,
        Some(glyph_lsp::Severity::Hint) => Severity::Hint,
        Some(glyph_lsp::Severity::Information | glyph_lsp::Severity::Other(_)) => Severity::Info,
    };
    Diagnostic {
        start: char_at(text, item.range.start, encoding),
        end: char_at(text, item.range.end, encoding),
        severity,
        message: item.message.clone(),
        source: item.source.clone(),
        code: item.code.as_ref().map(ToString::to_string),
        docs: item.href.clone(),
        server: 0,
    }
}
