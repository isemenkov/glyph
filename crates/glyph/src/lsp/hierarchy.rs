//! Call and type hierarchies: the symbols a tree starts from come from
//! the first of the document's servers that has them, each level under a
//! symbol from the server that wrote it.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use glyph_config::ServerFeature;
use glyph_core::position::LineCol;
use glyph_editor::{
    DocumentId, Editor, HierarchyItem, HierarchyKind, HierarchyRow, HierarchyView,
    Location as NavLocation, ServerFeatures,
};
use glyph_lsp::protocol::{self, RawJson};
use glyph_lsp::{Client, Hierarchy, HierarchyStep};
use serde::Deserialize;

use super::answer::{Answer, Asked, read_places};
use super::convert::{lsp_position, nav_location};
use super::fault::{Fault, Why};
use super::gather::{Kind, Route, Waiting};
use super::requests::Command;
use super::servers::ServerKey;
use super::{Lsp, LspDone};
use crate::workers::Workers;

/// A symbol of an answer and the place its row goes to.
#[derive(Debug)]
pub(crate) struct HierarchyPlace {
    item: protocol::HierarchyItem,
    uri: String,
    range: glyph_lsp::Range,
}

/// Each symbol at its first call, else at its name. The calls are in the
/// document of `caller`, or of the symbol itself without one.
pub(super) fn answer(
    seq: u64,
    items: Vec<protocol::HierarchyItem>,
    caller: Option<&str>,
) -> Answer {
    let places = items
        .into_iter()
        .map(
            |item| match item.calls.iter().min_by_key(|call| call.start) {
                Some(&range) => HierarchyPlace {
                    uri: caller.unwrap_or(&item.uri).to_owned(),
                    range,
                    item,
                },
                None => HierarchyPlace {
                    uri: item.uri.clone(),
                    range: item.selection_range,
                    item,
                },
            },
        )
        .collect();
    Answer::Hierarchy {
        seq,
        result: Ok(places),
    }
}

#[derive(Deserialize)]
struct ItemUri {
    uri: String,
}

/// Sends a hierarchy request; the answer at once when the server cannot
/// be asked.
pub(super) fn ask(client: &mut Client, asked: &mut Asked, command: Command) -> Option<Answer> {
    let (id, kind, waiting) = match command {
        Command::PrepareHierarchy {
            document,
            uri,
            seq,
            kind,
            position,
        } => {
            let hierarchy = match kind {
                HierarchyKind::Calls => Hierarchy::Call,
                HierarchyKind::Types => Hierarchy::Type,
            };
            (
                client.prepare_hierarchy(hierarchy, &uri, position),
                kind,
                Waiting::new(Kind::Hierarchy, seq, document, None),
            )
        }
        Command::HierarchyLevel {
            document,
            seq,
            view,
            raw,
        } => {
            let step = match view {
                HierarchyView::Incoming => HierarchyStep::IncomingCalls,
                HierarchyView::Outgoing => HierarchyStep::OutgoingCalls,
                HierarchyView::Supertypes => HierarchyStep::Supertypes,
                HierarchyView::Subtypes => HierarchyStep::Subtypes,
            };
            let caller = (view == HierarchyView::Outgoing)
                .then(|| serde_json::from_str::<ItemUri>(&raw.0).ok())
                .flatten()
                .map(|item| item.uri);
            (
                client.hierarchy_step(step, raw),
                view.kind(),
                Waiting {
                    caller,
                    ..Waiting::new(Kind::HierarchyLevel, seq, document, None)
                },
            )
        }
        _ => return None,
    };
    if id.is_none() {
        let message = format!("the language server has no {}", kind.feature());
        return Some(Answer::Hierarchy {
            seq: waiting.seq,
            result: Err(Fault::own(kind.feature(), message)),
        });
    }
    let waiting = Waiting {
        what: kind.feature(),
        ..waiting
    };
    asked.sent(client, id, waiting);
    None
}

impl Lsp {
    pub(super) fn prepare_hierarchy(
        &mut self,
        document: DocumentId,
        seq: u64,
        kind: HierarchyKind,
        position: LineCol,
    ) {
        let (feature, has): (ServerFeature, fn(&ServerFeatures) -> bool) = match kind {
            HierarchyKind::Calls => (ServerFeature::CallHierarchy, |f| f.call_hierarchy),
            HierarchyKind::Types => (ServerFeature::TypeHierarchy, |f| f.type_hierarchy),
        };
        self.route(Route::Hierarchy, document, seq, feature, has, |uri| {
            Command::PrepareHierarchy {
                document,
                uri,
                seq,
                kind,
                position: lsp_position(position.line, position.col),
            }
        });
    }

    /// Asks the server that wrote `item` for what is under it.
    pub(super) fn hierarchy_level(
        &mut self,
        document: DocumentId,
        seq: u64,
        view: HierarchyView,
        item: &HierarchyItem,
    ) {
        let key = self
            .servers
            .iter()
            .find(|(_, server)| server.id == item.server)
            .map(|(key, _)| key.clone());
        let Some(key) = key else {
            self.not_sent(Kind::HierarchyLevel, document, seq);
            return;
        };
        let command = Command::HierarchyLevel {
            document,
            seq,
            view,
            raw: RawJson(item.raw.to_string()),
        };
        self.ask(&key, command, None);
    }

    /// A hierarchy's symbols at their places in chars, as go-to
    /// locations are.
    pub(super) fn locate_hierarchy<T>(
        &self,
        editor: &mut Editor,
        workers: &Workers<T>,
        key: &ServerKey,
        seq: u64,
        result: Result<Vec<HierarchyPlace>, Fault>,
    ) where
        T: From<LspDone> + Send + 'static,
    {
        let server = self
            .servers
            .get(key)
            .and_then(|server| Some((server.id, server.encoding?)));
        let ended = || Fault::new(Kind::Hierarchy.what(), Why::Ended);
        let found = result.and_then(|places| Ok((places, server.ok_or_else(ended)?)));
        let (places, (server, encoding)) = match found {
            Ok(found) => found,
            Err(fault) => {
                editor.hierarchy_result(seq, Err(fault.shown(&key.name())), Instant::now());
                return;
            }
        };
        let mut located: Vec<Option<NavLocation>> = Vec::new();
        let mut closed: Vec<(usize, PathBuf, glyph_lsp::Range)> = Vec::new();
        let mut kept = Vec::new();
        for HierarchyPlace { item, uri, range } in places {
            let Some(path) = glyph_lsp::path_from_uri(&uri) else {
                continue;
            };
            if let Some(id) = editor.document_at(&path)
                && let Ok(text) = editor.document(id).map(|doc| doc.text().clone())
            {
                located.push(Some(nav_location(path, Some(id), &text, range, encoding)));
            } else {
                closed.push((located.len(), path, range));
                located.push(None);
            }
            kept.push(item);
        }
        let rows = move |located: Vec<Option<NavLocation>>| -> Vec<HierarchyRow> {
            kept.into_iter()
                .zip(located)
                .filter_map(|(item, location)| {
                    Some(HierarchyRow {
                        name: item.name,
                        kind: item.kind,
                        deprecated: item.deprecated,
                        detail: item.detail,
                        location: location?,
                        calls: item.calls.len(),
                        item: HierarchyItem {
                            server,
                            raw: Arc::from(item.raw.0),
                        },
                    })
                })
                .collect()
        };
        if closed.is_empty() {
            editor.hierarchy_result(seq, Ok(rows(located)), Instant::now());
            return;
        }
        let started = workers.blocking(
            move || {
                T::from(LspDone::HierarchyLocated {
                    seq,
                    result: Ok(rows(read_places(located, closed, encoding))),
                })
            },
            move |message| {
                T::from(LspDone::HierarchyLocated {
                    seq,
                    result: Err(format!("cannot read the symbols' places: {message}").into()),
                })
            },
        );
        if let Err(message) = started {
            editor.hierarchy_result(seq, Err(message.into()), Instant::now());
        }
    }
}
