#![no_main]

use glyph_lsp::protocol::{FormattingOptions, RawJson};
use glyph_lsp::{
    Client, CompletionTrigger, Goto, Hierarchy, HierarchyStep, Init, Position, Range, RequestId,
    SignatureTrigger,
};
use libfuzzer_sys::fuzz_target;
use serde_json::{Value, json};

const URI: &str = "file:///work/src/main.rs";

fuzz_target!(|data: &[u8]| {
    let mut client = ready();
    let asked = ask(&mut client);
    for message in data.split(|&byte| byte == 0) {
        let Some((&to, body)) = message.split_first() else {
            continue;
        };
        match asked.get(usize::from(to)) {
            Some(id) => {
                let mut answer =
                    format!(r#"{{"jsonrpc":"2.0","id":{},"result":"#, id.0).into_bytes();
                answer.extend_from_slice(body);
                answer.push(b'}');
                client.receive(&answer);
            }
            None => drop(client.receive(body)),
        }
        client.outgoing();
    }
});

fn receive(client: &mut Client, message: &Value) {
    client.receive(message.to_string().as_bytes());
}

/// A client whose server offers everything.
fn ready() -> Client {
    let mut client = Client::new(Init {
        process_id: None,
        client_name: "fuzz".to_owned(),
        client_version: None,
        root_uri: "file:///work".to_owned(),
        root_name: "work".to_owned(),
        initialization_options: None,
        snippet_support: true,
    });
    receive(
        &mut client,
        &json!({"jsonrpc": "2.0", "id": 1, "result": {"capabilities": {
            "positionEncoding": "utf-8",
            "textDocumentSync": 2,
            "hoverProvider": true,
            "definitionProvider": true,
            "callHierarchyProvider": true,
            "typeHierarchyProvider": true,
            "completionProvider": {"resolveProvider": true, "triggerCharacters": ["."]},
            "signatureHelpProvider": {"triggerCharacters": ["("]},
            "renameProvider": {"prepareProvider": true},
            "codeActionProvider": {"resolveProvider": true},
            "codeLensProvider": {"resolveProvider": true},
            "documentFormattingProvider": true,
            "documentSymbolProvider": true,
            "workspaceSymbolProvider": true,
            "colorProvider": true,
            "inlayHintProvider": true,
            "semanticTokensProvider": {
                "legend": {"tokenTypes": ["type", "variable"], "tokenModifiers": ["static"]},
                "full": {"delta": true}
            }
        }}}),
    );
    assert!(client.is_ready());
    client
}

/// One request of every kind whose answer is read, all waiting for it.
fn ask(client: &mut Client) -> Vec<RequestId> {
    let at = Position::new(0, 0);
    let range = Range { start: at, end: at };
    let raw = RawJson("{}".to_owned());
    if let Some(RequestId(id)) = client.semantic_tokens(URI) {
        let tokens = json!({"resultId": "1", "data": [0, 0, 2, 0, 0, 1, 4, 3, 1, 1]});
        receive(
            client,
            &json!({"jsonrpc": "2.0", "id": id, "result": tokens}),
        );
    }
    let asked = [
        client.hover(URI, at),
        client.completion(URI, at, CompletionTrigger::Invoked),
        client.signature_help(URI, at, SignatureTrigger::Invoked, None),
        client.goto(Goto::Definition, URI, at),
        client.prepare_rename(URI, at),
        client.rename(URI, at, "name"),
        client.code_action(URI, range, Vec::new()),
        client.resolve_code_action(&raw),
        client.formatting(
            URI,
            FormattingOptions {
                tab_size: 4,
                insert_spaces: true,
            },
        ),
        client.document_symbols(URI),
        client.document_colors(URI),
        client.semantic_tokens(URI),
        client.inlay_hints(URI, range),
        client.code_lenses(URI),
        client.resolve_code_lens(&raw),
        client.prepare_hierarchy(Hierarchy::Call, URI, at),
        client.hierarchy_step(HierarchyStep::IncomingCalls, raw),
        client.workspace_symbols("name"),
    ];
    let count = asked.len();
    let asked: Vec<RequestId> = asked.into_iter().flatten().collect();
    assert_eq!(asked.len(), count, "the server offers every request");
    asked
}
