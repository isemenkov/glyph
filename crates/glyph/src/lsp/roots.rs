use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glyph_config::{Language, LanguageServer, ServerFeature};
use glyph_editor::{DocumentId, ServerFeatures};
use log::warn;
use semver::Version;

use super::servers::{Ended, ServerKey};
use super::{Lsp, LspDone};
use crate::workers::Workers;

const MARKER_STOP: &str = ".git";

/// The project root found for each marker list a server entry names,
/// `None` where no directory has one of them.
pub(crate) type ServerRoots = BTreeMap<Vec<String>, Option<PathBuf>>;

/// The initialization options `RootOptions` gave each server command in
/// a root, `None` where it gave none.
pub(crate) type ServerOptions =
    BTreeMap<(String, PathBuf), Option<serde_json::Map<String, serde_json::Value>>>;

/// Initialization options a server entry takes from its project root,
/// added to those it is configured with, which win.
pub(crate) trait RootOptions: Send + std::marker::Sync {
    /// Whether `server` takes any; asked on the UI thread.
    fn wants(&self, server: &LanguageServer) -> bool;
    /// The options of `server` in `root`; on a worker, so it may block.
    fn options(
        &self,
        server: &LanguageServer,
        root: &Path,
    ) -> Option<serde_json::Map<String, serde_json::Value>>;
    /// The next `options` for `root` are found again.
    fn forget(&self, root: &Path);
}

/// The `RootOptions` servers take, if any.
#[derive(Clone, Default)]
pub(super) struct Hook(pub(super) Option<Arc<dyn RootOptions>>);

impl Hook {
    pub(super) fn wants(&self, server: &LanguageServer) -> bool {
        self.0.as_ref().is_some_and(|hook| hook.wants(server))
    }
}

impl std::fmt::Debug for Hook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "Hook(set)"
        } else {
            "Hook(none)"
        })
    }
}

/// A document's project root, its package versions, its servers' roots
/// and their options from those roots, as found on a worker.
pub(super) struct Roots {
    pub(super) root: PathBuf,
    pub(super) packages: BTreeMap<String, Option<Version>>,
    pub(super) servers: ServerRoots,
    pub(super) options: ServerOptions,
}

/// The highest directory from the file's up to the nearest one holding
/// `.git` that holds one of `markers`; the file's directory without one.
pub(crate) fn find_root(path: &Path, markers: &[String]) -> PathBuf {
    find_marker_root(path, markers).unwrap_or_else(|| path.parent().unwrap_or(path).to_path_buf())
}

/// The highest directory from the file's up to the nearest one holding
/// `.git` that holds one of `markers`, if one does.
pub(crate) fn find_marker_root(path: &Path, markers: &[String]) -> Option<PathBuf> {
    let dir = path.parent().unwrap_or(path);
    let mut top = None;
    for ancestor in dir.ancestors() {
        if markers.iter().any(|marker| ancestor.join(marker).exists()) {
            top = Some(ancestor);
        }
        if ancestor.join(MARKER_STOP).exists() {
            break;
        }
    }
    top.map(Path::to_path_buf)
}

pub(super) fn server_roots(language: &Language, path: &Path) -> ServerRoots {
    language
        .language_servers
        .iter()
        .filter_map(|server| server.markers(language).cloned())
        .map(|markers| {
            let found = find_marker_root(path, &markers);
            (markers, found)
        })
        .collect()
}

/// The root a server entry runs in: of its markers, else `root`; `None`
/// when its markers are required and none was found.
pub(super) fn entry_root<'a>(
    language: &Language,
    server: &LanguageServer,
    root: &'a Path,
    server_roots: &'a ServerRoots,
) -> Option<&'a Path> {
    let found = server
        .markers(language)
        .and_then(|markers| server_roots.get(markers))
        .and_then(Option::as_deref);
    match found {
        Some(found) => Some(found),
        None if server.roots_required => None,
        None => Some(root),
    }
}

/// The options the hook gives the language's servers that want them in
/// their roots.
fn root_options(
    hook: &Hook,
    language: &Language,
    root: &Path,
    server_roots: &ServerRoots,
) -> ServerOptions {
    let Some(hook) = &hook.0 else {
        return ServerOptions::new();
    };
    let mut options = ServerOptions::new();
    for server in &language.language_servers {
        if !hook.wants(server) {
            continue;
        }
        let Some(root) = entry_root(language, server, root, server_roots) else {
            continue;
        };
        let key = (server.command.clone(), root.to_path_buf());
        if let std::collections::btree_map::Entry::Vacant(entry) = options.entry(key) {
            entry.insert(hook.options(server, root));
        }
    }
    options
}

/// The entry with `extra`'s keys added to its initialization options
/// where it has none of its own.
pub(super) fn with_options(
    server: &LanguageServer,
    extra: Option<&serde_json::Map<String, serde_json::Value>>,
) -> LanguageServer {
    let mut server = server.clone();
    let Some(extra) = extra else {
        return server;
    };
    match &mut server.initialization_options {
        None => server.initialization_options = Some(serde_json::Value::Object(extra.clone())),
        Some(serde_json::Value::Object(own)) => {
            for (key, value) in extra {
                own.entry(key.clone()).or_insert_with(|| value.clone());
            }
        }
        Some(_) => {}
    }
    server
}

/// Finds the document's project root and the installed versions of
/// the packages its language's servers name on the workers; the
/// servers start once they are known.
pub(super) fn find_servers<T>(
    workers: &Workers<T>,
    document: DocumentId,
    path: PathBuf,
    language: Language,
    hook: Hook,
) where
    T: From<LspDone> + Send + 'static,
{
    let job_path = path.clone();
    let started = workers.blocking(
        move || {
            let root = find_root(&job_path, &language.roots);
            let packages = package_versions(&language, &job_path, &root);
            let server_roots = server_roots(&language, &job_path);
            let options = root_options(&hook, &language, &root, &server_roots);
            T::from(LspDone::Root {
                document,
                path: job_path,
                language,
                root,
                packages,
                server_roots,
                options,
            })
        },
        move |message| {
            warn!(
                "cannot find the project root of {}: {message}",
                path.display()
            );
            T::from(LspDone::Ended {
                key: ServerKey::unknown(),
                generation: 0,
                ended: Ended::NotStarted(message),
            })
        },
    );
    if let Err(message) = started {
        warn!("{message}");
    }
}

/// The installed versions of the packages the language's servers name.
fn package_versions(
    language: &Language,
    path: &Path,
    root: &Path,
) -> BTreeMap<String, Option<Version>> {
    language
        .language_servers
        .iter()
        .flat_map(|server| server.when_package.iter().chain(&server.unless_package))
        .map(|package| package.name.clone())
        .collect::<BTreeSet<String>>()
        .into_iter()
        .map(|name| {
            let version = crate::package::installed_version(path, root, &name);
            (name, version)
        })
        .collect()
}

/// The features its entry uses, the others off.
fn limited(features: &ServerFeatures, config: &LanguageServer) -> ServerFeatures {
    let uses = |feature| config.uses(feature);
    ServerFeatures {
        server: features.server.clone(),
        hover: features.hover && uses(ServerFeature::Hover),
        completion: features
            .completion
            .clone()
            .filter(|_| uses(ServerFeature::Completion)),
        resolve: features.resolve && uses(ServerFeature::Completion),
        signature: features
            .signature
            .clone()
            .filter(|_| uses(ServerFeature::SignatureHelp)),
        definition: features.definition && uses(ServerFeature::GotoDefinition),
        declaration: features.declaration && uses(ServerFeature::GotoDeclaration),
        type_definition: features.type_definition && uses(ServerFeature::GotoTypeDefinition),
        implementation: features.implementation && uses(ServerFeature::GotoImplementation),
        references: features.references && uses(ServerFeature::References),
        rename: features.rename.filter(|_| uses(ServerFeature::Rename)),
        code_action: features.code_action && uses(ServerFeature::CodeAction),
        formatting: features.formatting && uses(ServerFeature::Format),
        range_formatting: features.range_formatting && uses(ServerFeature::Format),
        document_symbols: features.document_symbols && uses(ServerFeature::DocumentSymbols),
        workspace_symbols: features.workspace_symbols && uses(ServerFeature::WorkspaceSymbols),
        document_colors: features.document_colors && uses(ServerFeature::DocumentColors),
        semantic_tokens: features.semantic_tokens && uses(ServerFeature::SemanticTokens),
        inlay_hints: features.inlay_hints && uses(ServerFeature::InlayHints),
        code_lens: features.code_lens && uses(ServerFeature::CodeLens),
        call_hierarchy: features.call_hierarchy && uses(ServerFeature::CallHierarchy),
        type_hierarchy: features.type_hierarchy && uses(ServerFeature::TypeHierarchy),
    }
}

/// `into` answering what `more` answers too; completion items are shown
/// as the first completing server's.
fn merge_features(into: &mut ServerFeatures, more: ServerFeatures) {
    fn union(into: &mut Vec<String>, more: Vec<String>) {
        for item in more {
            if !into.contains(&item) {
                into.push(item);
            }
        }
    }
    if into.completion.is_none() && more.completion.is_some() {
        into.server = more.server;
    }
    into.hover |= more.hover;
    into.completion = match (into.completion.take(), more.completion) {
        (Some(mut triggers), Some(others)) => {
            union(&mut triggers, others);
            Some(triggers)
        }
        (one, other) => one.or(other),
    };
    into.resolve |= more.resolve;
    into.signature = match (into.signature.take(), more.signature) {
        (Some((mut triggers, mut retriggers)), Some((others, more_retriggers))) => {
            union(&mut triggers, others);
            union(&mut retriggers, more_retriggers);
            Some((triggers, retriggers))
        }
        (one, other) => one.or(other),
    };
    into.definition |= more.definition;
    into.declaration |= more.declaration;
    into.type_definition |= more.type_definition;
    into.implementation |= more.implementation;
    into.references |= more.references;
    into.rename = match (into.rename, more.rename) {
        (Some(one), Some(other)) => Some(one || other),
        (one, other) => one.or(other),
    };
    into.code_action |= more.code_action;
    into.formatting |= more.formatting;
    into.range_formatting |= more.range_formatting;
    into.document_symbols |= more.document_symbols;
    into.workspace_symbols |= more.workspace_symbols;
    into.document_colors |= more.document_colors;
    into.semantic_tokens |= more.semantic_tokens;
    into.inlay_hints |= more.inlay_hints;
    into.code_lens |= more.code_lens;
    into.call_hierarchy |= more.call_hierarchy;
    into.type_hierarchy |= more.type_hierarchy;
}

impl Lsp {
    /// What the document's open servers answer together, each limited
    /// to the features its entry uses; completion items are shown as the
    /// first completing server's.
    pub(super) fn features_of(&self, document: DocumentId) -> ServerFeatures {
        let mut merged = ServerFeatures::default();
        let Some(doc) = self.documents.get(&document) else {
            return merged;
        };
        let mut first = None;
        for attached in doc.servers.iter().filter(|attached| attached.open) {
            let Some(server) = self.servers.get(&attached.key) else {
                continue;
            };
            first.get_or_insert_with(|| server.features.server.clone());
            merge_features(&mut merged, limited(&server.features, &attached.config));
        }
        if merged.server.is_empty() {
            merged.server = first.unwrap_or_default();
        }
        merged
    }
}
