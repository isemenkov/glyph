use std::ops;
use std::path::Path;
use std::sync::Arc;

use glyph_config::{Languages, Snippet};
use glyph_core::Rope;
use glyph_syntax::{Changed, Grammar, HIGHLIGHT_LINE_LIMIT, LanguageNames, Span, Syntax, Tree};

use super::{Editor, Highlighted};
use crate::agent::AgentPart;
use crate::cursor;
use crate::document::{DocumentId, ReadOnly};
use crate::error::EditorError;
use crate::lsp::diagnostic::{self, Diagnostic};
use crate::request::{LspRequest, Request, SyntaxRequest};
use crate::view::ViewId;

impl Editor {
    #[must_use]
    pub fn languages(&self) -> &Languages {
        &self.languages
    }

    /// The grammars injected languages resolve to: by the languages'
    /// names, then their file types, a later language winning.
    #[must_use]
    pub const fn language_names(&self) -> &LanguageNames {
        &self.language_names
    }

    /// The file types and grammars documents are highlighted by; every
    /// open document takes its language again.
    pub fn set_languages(&mut self, languages: Languages) {
        self.language_names = language_names(&languages);
        self.languages = Arc::new(languages);
        let ids: Vec<DocumentId> = self.documents.keys().copied().collect();
        for id in ids {
            self.pick_language(id);
        }
    }

    /// The snippets completion offers, each in documents of its languages.
    pub fn set_snippets(&mut self, snippets: Vec<Snippet>) {
        self.snippets = snippets;
    }

    /// The grammar and the language server of the document's language.
    /// A server is asked for when the language or path changes, after
    /// the old one is told the document closed.
    pub(crate) fn pick_language(&mut self, id: DocumentId) {
        let Some(doc) = self.documents.get(&id) else {
            return;
        };
        let commit = doc
            .path()
            .filter(|path| self.is_commit_path(path) || self.is_reword_path(path))
            .and_then(|_| {
                self.languages
                    .iter()
                    .find(|language| language.name == crate::git::commit::COMMIT_LANGUAGE)
            });
        let shown = doc
            .base_of
            .and_then(|of| self.documents.get(&of))
            .unwrap_or(doc);
        let named = shown.path().or_else(|| {
            shown
                .commit_file
                .as_ref()
                .map(|commit| commit.path.as_path())
        });
        let said = doc.agent.filter(|part| *part != AgentPart::Board);
        let said = said.and_then(|_| {
            self.languages
                .iter()
                .find(|language| language.name == "markdown")
        });
        let language = commit
            .or(said)
            .or_else(|| named.and_then(|path| self.languages.language_for(path)))
            .filter(|_| doc.read_only != Some(ReadOnly::Hex))
            .cloned();
        let grammar = language
            .as_ref()
            .and_then(|language| Grammar::from_name(&language.grammar));
        let name = language.as_ref().map(|language| language.name.clone());
        let server = language
            .filter(|language| !language.language_servers.is_empty())
            .filter(|_| doc.whole_file_features())
            .zip(doc.path().map(Path::to_path_buf));
        let wanted = server
            .as_ref()
            .map(|(language, path)| (language.name.clone(), path.clone()));
        let changed = doc.server != wanted;
        if changed {
            self.detach(id);
        }
        let Some(doc) = self.documents.get_mut(&id) else {
            return;
        };
        doc.set_grammar(grammar);
        doc.language = name;
        if changed && let Some((language, path)) = server {
            doc.server = wanted;
            self.requests.push(Request::Lsp(LspRequest::LanguageServer {
                document: id,
                path,
                language: Box::new(language),
            }));
        }
    }

    /// Replaces the document's diagnostics, their ranges cut to the
    /// text, and gives its views their inline rows again.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`.
    pub fn set_diagnostics(
        &mut self,
        document: DocumentId,
        mut items: Vec<Diagnostic>,
    ) -> Result<(), EditorError> {
        let doc = self
            .documents
            .get_mut(&document)
            .ok_or(EditorError::UnknownDocument(document))?;
        diagnostic::settle(&mut items, doc.rope.len_chars());
        doc.diagnostics = items;
        doc.diagnostics_stamp = self.serials.next_diagnostics();
        self.sync_diagnostic_blocks();
        Ok(())
    }

    /// Replaces the diagnostics one of the document's servers gave, as
    /// `set_diagnostics` does, keeping the other servers' ones.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`.
    pub fn set_server_diagnostics(
        &mut self,
        document: DocumentId,
        server: usize,
        items: Vec<Diagnostic>,
    ) -> Result<(), EditorError> {
        let doc = self.document_mut(document)?;
        let mut kept: Vec<Diagnostic> = doc
            .diagnostics
            .iter()
            .filter(|item| item.server != server)
            .cloned()
            .collect();
        kept.extend(items.into_iter().map(|item| Diagnostic { server, ..item }));
        self.set_diagnostics(document, kept)
    }

    /// The most severe diagnostic under the focused view's primary
    /// cursor.
    #[must_use]
    pub fn diagnostic_at_cursor(&self) -> Option<&Diagnostic> {
        let view = self.focused_view();
        let doc = self.documents.get(&view.document)?;
        let pos = cursor::cursor_position(doc.rope.slice(..), view.selection.primary());
        let end = doc.diagnostics.partition_point(|item| item.start <= pos);
        doc.diagnostics[..end]
            .iter()
            .filter(|item| item.covers(pos))
            .min_by_key(|item| item.severity)
    }

    /// The answer to `SyntaxRequest::Parse`; dropped unless the document is
    /// still at `version` with the grammar it was asked for. `changed`
    /// is what differs from the request's old tree, whose kept highlights
    /// are dropped; `None` drops all. `Ok` when taken, with the tree it
    /// replaced; `Err` with the tree when dropped. Freeing a big tree
    /// takes hundreds of microseconds, so the caller frees them off the
    /// frame.
    ///
    /// # Errors
    ///
    /// The tree, when the document moved on or lost its syntax.
    pub fn parse_result(
        &mut self,
        document: DocumentId,
        version: u64,
        tree: Tree,
        changed: Option<Changed>,
    ) -> Result<Option<Tree>, Tree> {
        if !self.is_current(document, version) {
            return Err(tree);
        }
        let rendered = self.before_reparse(document);
        let Some(doc) = self.documents.get_mut(&document) else {
            return Err(tree);
        };
        let Some(syntax) = doc.syntax.as_mut() else {
            return Err(tree);
        };
        let before = syntax.tree().map(Tree::id);
        let replaced = syntax.set_tree(tree);
        doc.block_edges.get_mut().reparsed(
            syntax,
            &doc.rope,
            self.settings.tab_width(),
            doc.version,
            before,
            changed.as_ref().map(|changed| &changed.syntax[..]),
        );
        let line_spans = doc.line_spans.get_mut();
        let conceals = doc.conceals.get_mut();
        if let Some(changed) = changed {
            line_spans.drop_bytes(&doc.rope, &changed.highlights);
            conceals.reparsed(&doc.rope, Some(&changed.highlights));
        } else {
            line_spans.clear();
            conceals.reparsed(&doc.rope, None);
        }
        self.document_reparsed(rendered);
        Ok(replaced)
    }

    /// The highlights of the view's document over `lines`, sorted, in
    /// bytes of the text; lines over `HIGHLIGHT_LINE_LIMIT` bytes have
    /// none. Empty without syntax. Each view's last answer is kept and
    /// given again while document, version, tree and lines stay the same;
    /// answers of closed views are dropped when an answer is kept. The
    /// answer is built from the document's highlights per line, querying
    /// the lines it lacks; it keeps the lines within a screen of what its
    /// views asked for last.
    #[must_use]
    pub fn highlights(&self, view: ViewId, lines: ops::Range<usize>) -> Arc<[Span]> {
        let Some((document, doc)) = self.views.get(&view).and_then(|view| {
            self.documents
                .get(&view.document)
                .map(|doc| (view.document, doc))
        }) else {
            return Arc::new([]);
        };
        let Some(syntax) = &doc.syntax else {
            return Arc::new([]);
        };
        let mut highlighted = self.caches.highlighted().borrow_mut();
        if let Some(last) = highlighted.get(&view)
            && last.document == document
            && last.version == doc.version
            && last.tree == syntax.tree().map(Tree::id)
            && last.lines == lines
        {
            return Arc::clone(&last.spans);
        }
        let mut line_spans = doc.line_spans.borrow_mut();
        let spans: Arc<[Span]> = if syntax.tree().is_some() {
            line_spans.fill(syntax, &doc.rope, lines.clone());
            line_spans.collect(&doc.rope, lines.clone()).into()
        } else {
            Arc::new([])
        };
        highlighted.retain(|id, _| self.views.contains_key(id));
        highlighted.insert(
            view,
            Highlighted {
                document,
                version: doc.version,
                tree: syntax.tree().map(Tree::id),
                lines,
                spans: Arc::clone(&spans),
            },
        );
        let kept: Vec<ops::Range<usize>> = highlighted
            .values()
            .filter(|last| last.document == document)
            .map(|last| {
                let screen = last.lines.len();
                last.lines.start.saturating_sub(screen)..last.lines.end.saturating_add(screen)
            })
            .collect();
        line_spans.keep(&kept);
        spans
    }

    /// Asks for a parse of every document whose tree is behind its text,
    /// unless asked at this version already.
    pub(super) fn queue_parses(&mut self) {
        for (&document, doc) in &mut self.documents {
            let Some(syntax) = &doc.syntax else {
                continue;
            };
            if !syntax.needs_parse() || doc.parse_asked == Some(doc.version) {
                continue;
            }
            doc.parse_asked = Some(doc.version);
            self.requests.push(Request::Syntax(SyntaxRequest::Parse {
                document,
                version: doc.version,
                grammar: syntax.grammar(),
                text: doc.rope.clone(),
                old: syntax.tree().cloned(),
            }));
        }
    }
}

/// Each language's name, then each file type, later languages first.
pub(super) fn language_names(languages: &Languages) -> LanguageNames {
    let grammars: Vec<(&glyph_config::Language, Grammar)> = languages
        .iter()
        .filter_map(|language| Some((language, Grammar::from_name(&language.grammar)?)))
        .collect();
    let names = grammars
        .iter()
        .rev()
        .map(|&(language, grammar)| (language.name.clone(), grammar));
    let types = grammars.iter().rev().flat_map(|&(language, grammar)| {
        language
            .file_types
            .iter()
            .map(move |file_type| (file_type.clone(), grammar))
    });
    LanguageNames::new(names.chain(types).collect::<Vec<_>>())
}

/// `glyph_syntax::highlights` over the lines, skipping lines over
/// `HIGHLIGHT_LINE_LIMIT` bytes.
pub(crate) fn highlight_lines(syntax: &Syntax, text: &Rope, lines: ops::Range<usize>) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut run: Option<ops::Range<usize>> = None;
    for line in lines.start..lines.end.min(text.len_lines()) {
        let (start, end) = (text.line_to_byte(line), text.line_to_byte(line + 1));
        if end - start > HIGHLIGHT_LINE_LIMIT {
            if let Some(bytes) = run.take() {
                spans.extend(glyph_syntax::highlights(syntax, text, bytes));
            }
            continue;
        }
        run = Some(run.map_or(start..end, |bytes| bytes.start..end));
    }
    if let Some(bytes) = run {
        spans.extend(glyph_syntax::highlights(syntax, text, bytes));
    }
    spans
}
