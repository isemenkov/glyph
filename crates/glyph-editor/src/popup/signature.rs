use glyph_core::position::Encoding as PositionEncoding;

use super::{SignatureAsk, SignaturePopup, SignatureTrigger};
use crate::document::DocumentId;
use crate::editor::Editor;
use crate::lsp::server_messages::ServerFailure;
use crate::lsp::signature::SignatureHelp;
use crate::markup::Markup;
use crate::mode::Mode;
use crate::request::{LspRequest, Request};
use crate::sync;
use crate::view::ViewId;

impl SignaturePopup {
    #[must_use]
    pub const fn view(&self) -> ViewId {
        self.view
    }

    #[must_use]
    pub const fn markup(&self) -> &Markup {
        &self.markup
    }

    #[must_use]
    pub const fn help(&self) -> &SignatureHelp {
        &self.help
    }

    /// The signature shown.
    #[must_use]
    pub const fn active(&self) -> usize {
        self.active
    }
}

impl Editor {
    /// Asks for signature help at the primary cursor, passing the help
    /// shown now when `retrigger`.
    pub(crate) fn ask_signature(&mut self, trigger: SignatureTrigger) {
        if self.window.mode != Mode::Insert {
            return;
        }
        let view = self.window.focused;
        let document = self.focused_view().document();
        let Some((features, encoding)) = self.features(document) else {
            return;
        };
        if features.signature.is_none() {
            return;
        }
        self.flush_changes(document);
        let pos = self.primary_cursor();
        let doc = self.focused_document();
        let (text, version) = (doc.text().clone(), doc.version());
        let retrigger = self.window.popups.signature.is_some();
        let seq = self.next_popup_seq();
        self.window.popups.signature_ask = Some(SignatureAsk {
            seq,
            document,
            version,
            view,
            commanded: false,
        });
        self.requests.push(Request::Lsp(LspRequest::SignatureHelp {
            document,
            version,
            seq,
            position: sync::position(text.slice(..), pos, encoding),
            text,
            trigger,
            retrigger,
        }));
    }

    /// The answer to `LspRequest::SignatureHelp`; dropped unless it is the
    /// latest asked and the text is unchanged; `None` closes the box.
    /// True when taken.
    pub(crate) fn signature_result_here(
        &mut self,
        document: DocumentId,
        seq: u64,
        help: Option<SignatureHelp>,
    ) -> bool {
        let Some(ask) = self.window.popups.signature_ask else {
            return false;
        };
        if ask.seq != seq || ask.document != document || !self.is_current(document, ask.version) {
            return false;
        }
        self.window.popups.signature_ask = None;
        let help = help.filter(|help| !help.signatures.is_empty());
        let Some(help) = help else {
            self.window.popups.signature = None;
            return true;
        };
        if self.window.mode != Mode::Insert || self.window.focused != ask.view {
            return true;
        }
        let active = help
            .active_signature
            .unwrap_or(0)
            .min(help.signatures.len() - 1);
        self.window.popups.signature = Some(SignaturePopup {
            view: ask.view,
            document,
            markup: Markup::default(),
            help,
            active,
        });
        self.refresh_signature();
        true
    }

    /// The `signature_help` command: as `ask_signature`, what keeps it
    /// from being answered shown.
    pub(super) fn command_signature(&mut self) {
        if self.window.mode != Mode::Insert {
            return;
        }
        if let Err(message) = self.served() {
            self.set_message(message);
            return;
        }
        self.ask_signature(SignatureTrigger::Invoked);
        if let Some(ask) = &mut self.window.popups.signature_ask {
            ask.commanded = true;
        }
    }

    pub(crate) fn signature_failed_here(
        &mut self,
        document: DocumentId,
        seq: u64,
        failure: ServerFailure,
    ) -> bool {
        let commanded = self
            .window
            .popups
            .signature_ask
            .is_some_and(|ask| ask.commanded);
        if !self.signature_result_here(document, seq, None) {
            return false;
        }
        if commanded {
            self.show_failure(failure);
        }
        true
    }

    pub(super) fn refresh_signature(&mut self) {
        let Some(signature) = &self.window.popups.signature else {
            return;
        };
        let encoding = self
            .documents
            .get(&signature.document)
            .and_then(|doc| doc.synced.as_ref())
            .map_or(PositionEncoding::Utf16, |synced| synced.encoding);
        let markup = signature
            .help
            .markup(signature.active, encoding, &self.languages);
        if let Some(signature) = &mut self.window.popups.signature {
            signature.markup = markup;
        }
    }
}
