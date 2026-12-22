//! Code lenses: the commands and the servers of each document's lenses,
//! whose titles the editor shows.

use std::collections::BTreeMap;

use glyph_core::position::Encoding;
use glyph_core::{Rope, RopeSlice};
use glyph_editor::{CodeLens, DocumentId, Editor};
use glyph_lsp::protocol::{self, CodeLensItem, RawJson};

use super::Lsp;
use super::answer::Answer;
use super::convert::char_at;
use super::gather::Kind;
use super::requests::Command;
use super::servers::ServerKey;

const LENS_GONE: &str = "the language server no longer has this code lens";

/// The lenses of a document, merged from its servers.
#[derive(Debug)]
pub(super) struct Lenses {
    /// The editor's request they answer.
    seq: u64,
    items: Vec<Lens>,
    /// The lens each resolve request under way is for.
    resolving: BTreeMap<u64, usize>,
}

#[derive(Debug)]
struct Lens {
    key: ServerKey,
    /// As the server wrote it, to resolve it.
    raw: RawJson,
    command: Option<protocol::Command>,
}

/// Each lens with its start in chars of `text`.
pub(super) fn placed(
    text: &Rope,
    lenses: &[CodeLensItem],
    encoding: Encoding,
) -> Vec<(usize, CodeLensItem)> {
    let text: RopeSlice<'_> = text.slice(..);
    lenses
        .iter()
        .map(|item| (char_at(text, item.lens.range.start, encoding), item.clone()))
        .collect()
}

impl Lsp {
    /// The lenses of a document's servers, in the servers' order; `None`
    /// when every one failed.
    pub(super) fn code_lenses(
        &mut self,
        editor: &mut Editor,
        document: DocumentId,
        seq: u64,
        found: Option<Vec<(ServerKey, usize, CodeLensItem)>>,
    ) {
        let Some(found) = found else {
            editor.code_lenses_result(document, seq, None);
            return;
        };
        let shown = found
            .iter()
            .map(|(_, pos, item)| CodeLens {
                pos: *pos,
                title: item
                    .lens
                    .command
                    .as_ref()
                    .map(|command| command.title.clone()),
            })
            .collect();
        let lenses = Lenses {
            seq,
            items: found
                .into_iter()
                .map(|(key, _, item)| Lens {
                    key,
                    raw: item.raw,
                    command: item.lens.command,
                })
                .collect(),
            resolving: BTreeMap::new(),
        };
        if editor.code_lenses_result(document, seq, Some(shown)) {
            self.lenses.insert(document, lenses);
        }
    }

    pub(super) fn resolve_lenses(
        &mut self,
        editor: &mut Editor,
        document: DocumentId,
        seq: u64,
        indexes: &[usize],
    ) {
        for &index in indexes {
            let asked = self
                .lenses
                .get_mut(&document)
                .filter(|list| list.seq == seq)
                .and_then(|list| {
                    let lens = list.items.get(index)?;
                    self.next_lens += 1;
                    list.resolving.insert(self.next_lens, index);
                    Some((lens.key.clone(), lens.raw.clone()))
                });
            let Some((key, raw)) = asked else {
                editor.code_lens_resolved(document, seq, index, "");
                continue;
            };
            let command = Command::ResolveLens {
                document,
                seq: self.next_lens,
                raw,
            };
            self.ask(&key, command, None);
        }
    }

    /// One server's lenses, or a lens's command, handed to the editor.
    pub(super) fn lens_answer(&mut self, editor: &mut Editor, key: &ServerKey, answer: Answer) {
        match answer {
            Answer::CodeLenses {
                document,
                seq,
                result,
            } => {
                let found = result.ok().map(|lenses| {
                    lenses
                        .into_iter()
                        .map(|(pos, item)| (key.clone(), pos, item))
                        .collect()
                });
                self.code_lenses(editor, document, seq, found);
            }
            Answer::LensResolved {
                document,
                seq,
                result,
            } => self.lens_resolved(editor, document, seq, result.ok().flatten()),
            _ => {}
        }
    }

    /// The answer to the resolve request `resolve`; a lens that got no
    /// command shows nothing.
    fn lens_resolved(
        &mut self,
        editor: &mut Editor,
        document: DocumentId,
        resolve: u64,
        command: Option<protocol::Command>,
    ) {
        let Some(list) = self.lenses.get_mut(&document) else {
            return;
        };
        let Some(index) = list.resolving.remove(&resolve) else {
            return;
        };
        let title = command
            .as_ref()
            .map_or_default(|command| command.title.clone());
        if let Some(lens) = list.items.get_mut(index) {
            lens.command = command;
        }
        editor.code_lens_resolved(document, list.seq, index, &title);
    }

    /// Runs lens `index` of the list `seq` on its server.
    pub(super) fn run_lens(
        &mut self,
        editor: &mut Editor,
        document: DocumentId,
        seq: u64,
        index: usize,
    ) {
        let found = self
            .lenses
            .get(&document)
            .filter(|list| list.seq == seq)
            .and_then(|list| list.items.get(index))
            .and_then(|lens| Some((lens.key.clone(), lens.command.clone()?)));
        match found {
            Some((key, command)) => {
                self.run_command(editor, &key, document, command, Kind::ExecuteLens);
            }
            None => editor.set_message(LENS_GONE),
        }
    }
}
