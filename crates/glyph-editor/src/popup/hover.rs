use super::{Doc, HoverAsk, HoverPopup};
use crate::document::DocumentId;
use crate::editor::Editor;
use crate::lsp::diagnostic;
use crate::lsp::server_messages::ServerFailure;
use crate::markup::{Markup, Role};
use crate::request::{LspRequest, Request};
use crate::sync;
use crate::view::ViewId;

impl HoverPopup {
    #[must_use]
    pub const fn view(&self) -> ViewId {
        self.view
    }

    /// The char the popup is anchored at.
    #[must_use]
    pub const fn anchor(&self) -> usize {
        self.anchor
    }

    #[must_use]
    pub const fn markup(&self) -> &Markup {
        &self.markup
    }

    /// The first row shown.
    #[must_use]
    pub const fn scroll(&self) -> usize {
        self.scroll
    }
}

impl Editor {
    /// The hover popup at the primary cursor: the diagnostics there at
    /// once, the server's documentation when it comes.
    pub(crate) fn open_hover(&mut self) {
        self.window.popups.close_hover();
        let view = self.window.focused;
        let document = self.focused_view().document();
        let pos = self.primary_cursor();
        let doc = self.focused_document();
        let mut markup = Markup::default();
        for item in diagnostic::under(doc.diagnostics(), pos) {
            let mut pieces = vec![
                (
                    item.severity.name().to_owned(),
                    Role::Severity(item.severity),
                ),
                (": ".to_owned(), Role::Text),
                (item.message.clone(), Role::Text),
            ];
            if let Some(origin) = item.origin() {
                pieces.push((format!(" ({origin})"), Role::Dim));
            }
            if let Some(link) = &item.docs {
                pieces.push(("\n".to_owned(), Role::Text));
                pieces.push((link.clone(), Role::Link));
            }
            markup.push_paragraph(pieces);
        }
        let diagnostics = !markup.is_empty();
        let asked = match self.features(document) {
            Some((features, encoding)) if features.hover => Some(encoding),
            _ => None,
        };
        if let Some(encoding) = asked {
            self.flush_changes(document);
            let seq = self.next_popup_seq();
            let doc = self.focused_document();
            let text = doc.text().clone();
            let version = doc.version();
            self.window.popups.hover_ask = Some(HoverAsk {
                seq,
                document,
                version,
            });
            self.requests.push(Request::Lsp(LspRequest::Hover {
                document,
                version,
                seq,
                position: sync::position(text.slice(..), pos, encoding),
                text,
            }));
        } else if !diagnostics {
            let message = match self.features(document) {
                Some(_) => None,
                None => self.no_server(document),
            };
            self.set_message(message.unwrap_or_else(|| "no hover information".to_owned()));
            return;
        }
        if diagnostics {
            self.window.popups.hover = Some(HoverPopup {
                view,
                document,
                anchor: pos,
                markup,
                diagnostics,
                scroll: 0,
                target: None,
            });
        }
    }

    /// The answer to `LspRequest::Hover`; dropped unless it is the latest
    /// one asked and the text is unchanged. True when taken.
    pub(crate) fn hover_result_here(
        &mut self,
        document: DocumentId,
        seq: u64,
        contents: Option<Doc>,
    ) -> bool {
        let Some(ask) = self.window.popups.hover_ask else {
            return false;
        };
        if ask.seq != seq || ask.document != document || !self.is_current(document, ask.version) {
            return false;
        }
        self.window.popups.hover_ask = None;
        let contents = contents.map(|doc| doc.markup(&self.languages));
        let contents = contents.filter(|markup| !markup.is_empty());
        match (&mut self.window.popups.hover, contents) {
            (Some(hover), Some(contents)) => {
                if hover.diagnostics {
                    hover.markup.push_rule();
                }
                hover.markup.append(contents);
            }
            (None, Some(markup)) => {
                if self.focused_view().document() != document {
                    return true;
                }
                let anchor = self.primary_cursor();
                self.window.popups.hover = Some(HoverPopup {
                    view: self.window.focused,
                    document,
                    anchor,
                    markup,
                    diagnostics: false,
                    scroll: 0,
                    target: None,
                });
            }
            (Some(_), None) => {}
            (None, None) => self.set_message("no hover information"),
        }
        self.window.popups.clamp_hover();
        true
    }

    pub(crate) fn hover_failed_here(
        &mut self,
        document: DocumentId,
        seq: u64,
        failure: ServerFailure,
    ) -> bool {
        let Some(ask) = self.window.popups.hover_ask else {
            return false;
        };
        if ask.seq != seq || ask.document != document || !self.is_current(document, ask.version) {
            return false;
        }
        self.window.popups.hover_ask = None;
        self.show_failure(failure);
        true
    }
}
