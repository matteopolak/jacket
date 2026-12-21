//! Encoding results into the protocol's JSON shapes.
use jaic::lints::Tag;
use serde_json::{Value, json};

use super::helpers::array;
use super::methods::ServerCommand;
use crate::{
    CallHierarchyCall, CallHierarchyItem, CodeAction, CodeLens, Command, Diagnostic,
    DiagnosticCode, DiagnosticSeverity, DocumentSymbol, Expansion, FoldingRange, Hover, InlayHint,
    InlayHintKind, Location, MarkupKind, Position, RelatedInformation, SelectionRange,
    SemanticToken, SemanticTokenKind, SignatureHelp, SymbolInformation, SymbolKind,
    TOKEN_MODIFIERS,
};

// Domain enums have no protocol discriminants. Only this JSON boundary maps LSP values.
/// The diagnostics of document `uri` for a pull: the report is `unchanged` when the client's
/// last result id still describes them. A workspace report's items (`listed`) name their
/// document and version.
pub(super) fn document_report(
    uri: &str,
    listed: bool,
    version: Option<i32>,
    diagnostics: &[Diagnostic],
    previous: Option<&str>,
) -> Value {
    let items = serde_json::to_value(DiagnosticsWire {
        uri,
        diagnostics,
    })
    .unwrap_or_default();
    let result_id = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();

        items.to_string().hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    };
    let mut report = if previous == Some(result_id.as_str()) {
        json!({ "kind": "unchanged", "resultId": result_id })
    } else {
        json!({ "kind": "full", "resultId": result_id, "items": items })
    };

    if listed {
        report["uri"] = json!(uri);
        report["version"] = json!(version);
    }

    report
}

/// The diagnostics of document `uri` as published: each one, followed by a hint at every
/// place in `uri` one of its notes points to. Clients mark a note's place only through such a
/// diagnostic. A hint carries `data: {"related": true}` and reads on its own: its note, then
/// the whole diagnostic, whose place comes first in its related information and its other
/// notes after.
///
/// An error at `it.name` whose note is at the call that instantiated its procedure puts this
/// hint on the call:
///
/// ```text
/// `find` is instantiated here with `T = s64`
/// error: type `s64` has no member `name`
/// ```
struct DiagnosticsWire<'a> {
    uri: &'a str,
    diagnostics: &'a [Diagnostic],
}

impl serde::Serialize for DiagnosticsWire<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = serializer.serialize_seq(None)?;

        for diagnostic in self.diagnostics {
            seq.serialize_element(&DiagnosticWire {
                diagnostic,
                hint: false,
            })?;

            for hint in note_hints(self.uri, diagnostic) {
                seq.serialize_element(&DiagnosticWire {
                    diagnostic: &hint,
                    hint: true,
                })?;
            }
        }

        seq.end()
    }
}

/// A message for the client: JSON made as a value, or the diagnostics of a document to
/// publish (with its version when it is open), written straight to text when sent: a value of
/// thousands of them is slow to build.
pub(super) enum Message {
    Json(Value),
    Publish(crate::session::WorkspaceReport),
}

impl From<Value> for Message {
    fn from(value: Value) -> Self {
        Message::Json(value)
    }
}

impl Message {
    pub(super) fn text(&self) -> serde_json::Result<String> {
        match self {
            Message::Json(value) => serde_json::to_string(value),
            Message::Publish((uri, version, diagnostics)) => serde_json::to_string(&PublishWire {
                uri,
                version: *version,
                diagnostics,
            }),
        }
    }
}

/// `DiagnosticsWire` as a `textDocument/publishDiagnostics` notification.
struct PublishWire<'a> {
    uri: &'a str,
    version: Option<i32>,
    diagnostics: &'a [Diagnostic],
}

impl serde::Serialize for PublishWire<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;

        struct Params<'b>(&'b PublishWire<'b>);

        impl serde::Serialize for Params<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let publish = self.0;
                let mut map = serializer.serialize_map(None)?;

                map.serialize_entry("uri", publish.uri)?;

                if let Some(version) = publish.version {
                    map.serialize_entry("version", &version)?;
                }

                map.serialize_entry(
                    "diagnostics",
                    &DiagnosticsWire {
                        uri: publish.uri,
                        diagnostics: publish.diagnostics,
                    },
                )?;
                map.end()
            }
        }

        let mut map = serializer.serialize_map(Some(3))?;

        map.serialize_entry("jsonrpc", "2.0")?;
        map.serialize_entry("method", "textDocument/publishDiagnostics")?;
        map.serialize_entry("params", &Params(self))?;
        map.end()
    }
}

/// The hints `diagnostic` adds at the places in `uri` its notes point to (see
/// `DiagnosticsWire`).
fn note_hints<'a>(
    uri: &'a str,
    diagnostic: &'a Diagnostic,
) -> impl Iterator<Item = Diagnostic> + 'a {
    diagnostic
        .related
        .iter()
        .enumerate()
        .filter(move |(_, note)| note.uri == uri && note.range != diagnostic.range)
        .map(move |(n, note)| {
            let primary = RelatedInformation {
                uri: uri.to_string(),
                range: diagnostic.range,
                message: diagnostic.message.lines().next().unwrap_or_default().into(),
            };
            let others = (diagnostic.related.iter().enumerate())
                .filter(|&(m, _)| m != n)
                .map(|(_, other)| other.clone());

            Diagnostic {
                compiler_code: None,
                range: note.range,
                severity: DiagnosticSeverity::Hint,
                code: diagnostic.code,
                message: format!(
                    "{}\n{}: {}",
                    note.message,
                    severity_name(diagnostic.severity),
                    diagnostic.message
                ),
                related: std::iter::once(primary).chain(others).collect(),
            }
        })
}

fn severity_name(severity: DiagnosticSeverity) -> &'static str {
    match severity {
        DiagnosticSeverity::Error => "error",
        DiagnosticSeverity::Warning => "warning",
        DiagnosticSeverity::Information => "info",
        DiagnosticSeverity::Hint => "hint",
    }
}

pub(super) fn diagnostic_wire(diagnostic: &Diagnostic) -> Value {
    serde_json::to_value(DiagnosticWire {
        diagnostic,
        hint: false,
    })
    .unwrap_or_default()
}

/// An object of one field.
struct Entry<'a, V>(&'a str, V);

impl<V: serde::Serialize> serde::Serialize for Entry<'_, V> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(1))?;

        map.serialize_entry(self.0, &self.1)?;
        map.end()
    }
}

/// A diagnostic as the protocol writes it; a `hint` is marked `data: {"related": true}`.
struct DiagnosticWire<'a> {
    diagnostic: &'a Diagnostic,
    hint: bool,
}

impl serde::Serialize for DiagnosticWire<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;

        struct Note<'b>(&'b RelatedInformation);
        struct Location<'b>(&'b RelatedInformation);

        impl serde::Serialize for Location<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut map = serializer.serialize_map(Some(2))?;

                map.serialize_entry("uri", &self.0.uri)?;
                map.serialize_entry("range", &self.0.range)?;
                map.end()
            }
        }

        impl serde::Serialize for Note<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut map = serializer.serialize_map(Some(2))?;

                map.serialize_entry("location", &Location(self.0))?;
                map.serialize_entry("message", &self.0.message)?;
                map.end()
            }
        }

        let diagnostic = self.diagnostic;
        let severity = match diagnostic.severity {
            DiagnosticSeverity::Error => 1,
            DiagnosticSeverity::Warning => 2,
            DiagnosticSeverity::Information => 3,
            DiagnosticSeverity::Hint => 4,
        };
        let (code, source) = diagnostic.code.wire();
        let mut map = serializer.serialize_map(None)?;

        map.serialize_entry("range", &diagnostic.range)?;
        map.serialize_entry("severity", &severity)?;

        if diagnostic.code != DiagnosticCode::Inactive {
            map.serialize_entry("code", code)?;
        }

        map.serialize_entry("source", source)?;
        map.serialize_entry("message", &diagnostic.message)?;

        if !diagnostic.related.is_empty() {
            map.serialize_entry(
                "relatedInformation",
                &diagnostic.related.iter().map(Note).collect::<Vec<_>>(),
            )?;
        }

        if let DiagnosticCode::Rule(rule) = diagnostic.code {
            map.serialize_entry("codeDescription", &Entry("href", rule.url()))?;

            match rule.tag {
                // `DiagnosticTag.Unnecessary`: the editor fades what nothing uses.
                Some(Tag::Unnecessary) => map.serialize_entry("tags", &[1])?,
                // `DiagnosticTag.Deprecated`: the editor strikes it through.
                Some(Tag::Deprecated) => map.serialize_entry("tags", &[2])?,
                None => {}
            }
        }

        if diagnostic.code == DiagnosticCode::Inactive {
            // `DiagnosticTag.Unnecessary`: faded, with no squiggle.
            map.serialize_entry("tags", &[1])?;
        }

        if self.hint {
            map.serialize_entry("data", &Entry("related", true))?;
        }

        map.end()
    }
}

/// The symbols of a document as the protocol writes them.
pub(super) fn encode_symbols(symbols: &[DocumentSymbol]) -> String {
    serde_json::to_string(&SymbolsWire(symbols)).expect("an outline has only string keys")
}

/// Symbols serialized straight to text.
struct SymbolsWire<'a>(&'a [DocumentSymbol]);

impl serde::Serialize for SymbolsWire<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(SymbolWire))
    }
}

struct SymbolWire<'a>(&'a DocumentSymbol);

impl serde::Serialize for SymbolWire<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let symbol = self.0;
        let mut map = serializer.serialize_map(None)?;

        map.serialize_entry("name", &symbol.name)?;
        map.serialize_entry("detail", &symbol.detail)?;
        map.serialize_entry("kind", &symbol_kind_wire(symbol.kind))?;
        map.serialize_entry("range", &symbol.range)?;
        map.serialize_entry("selectionRange", &symbol.selection_range)?;

        if !symbol.children.is_empty() {
            map.serialize_entry("children", &SymbolsWire(&symbol.children))?;
        }

        map.end()
    }
}

pub(super) fn hierarchy_item_wire(item: &CallHierarchyItem) -> Value {
    json!({
        "name": item.name,
        "kind": symbol_kind_wire(item.kind),
        "detail": item.detail,
        "uri": item.uri,
        "range": item.range,
        "selectionRange": item.selection_range,
    })
}

/// `side` is `from` for an incoming call and `to` for an outgoing one.
pub(super) fn hierarchy_call_wire(call: &CallHierarchyCall, side: &str) -> Value {
    json!({ side: hierarchy_item_wire(&call.item), "fromRanges": call.from_ranges })
}

pub(super) fn selection_wire(selection: &SelectionRange) -> Value {
    let mut value = json!({ "range": selection.range });

    if let Some(parent) = &selection.parent {
        value["parent"] = selection_wire(parent);
    }

    value
}

fn location_wire(location: &Location) -> Value {
    json!({ "uri": location.uri, "range": location.range })
}

pub(super) fn locations_wire(locations: &[Location]) -> Value {
    Value::Array(locations.iter().map(location_wire).collect())
}

fn symbol_kind_wire(kind: SymbolKind) -> u32 {
    match kind {
        SymbolKind::File => 1,
        SymbolKind::Namespace => 2,
        SymbolKind::TypeAlias => 5,
        SymbolKind::Property => 7,
        SymbolKind::Enum => 10,
        SymbolKind::Function => 12,
        SymbolKind::Variable => 13,
        SymbolKind::Constant => 14,
        SymbolKind::EnumMember => 22,
        SymbolKind::Struct => 23,
        SymbolKind::Boolean => 17,
        SymbolKind::Event => 24,
    }
}

pub(super) fn symbol_information_wire(symbol: &SymbolInformation) -> Value {
    let mut value = json!({
        "name": symbol.name,
        "kind": symbol_kind_wire(symbol.kind),
        "location": location_wire(&symbol.location),
    });

    if let Some(container) = &symbol.container {
        value["containerName"] = json!(container);
    }

    value
}

pub(super) fn folding_wire(range: &FoldingRange) -> Value {
    let mut value = json!({ "startLine": range.start_line, "endLine": range.end_line });

    if range.imports {
        value["kind"] = json!("imports");
    }

    value
}

pub(super) fn inlay_wire(hint: &InlayHint) -> Value {
    let mut value = json!({
        "position": hint.position,
        "label": hint.label,
        "paddingLeft": hint.padding_left,
        "paddingRight": hint.padding_right,
    });

    if let Some(kind) = hint.kind {
        value["kind"] = json!(match kind {
            InlayHintKind::Type => 1,
            InlayHintKind::Parameter => 2,
        });
    }

    if let Some(tooltip) = &hint.tooltip {
        value["tooltip"] = json!(tooltip);
    }

    if let Some(edit) = &hint.text_edit {
        value["textEdits"] = json!([{ "range": edit.range, "newText": edit.new_text }]);
    }

    value
}

/// Documentation as the client asked for it: a `MarkupContent`, or a plain string.
fn documentation_wire(kind: MarkupKind, text: &str) -> Value {
    match kind {
        MarkupKind::Markdown => json!({ "kind": "markdown", "value": text }),
        MarkupKind::PlainText => json!(text),
    }
}

pub(super) fn signature_wire(help: &SignatureHelp, kind: MarkupKind) -> Value {
    let signatures: Vec<Value> = help
        .signatures
        .iter()
        .map(|s| {
            let parameters: Vec<Value> = s
                .parameters
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let mut wire = json!({ "label": p });

                    if let Some(Some(doc)) = s.parameter_docs.get(i) {
                        wire["documentation"] = documentation_wire(kind, doc);
                    }

                    wire
                })
                .collect();
            let mut wire = json!({ "label": s.label, "parameters": parameters });

            if let Some(doc) = &s.documentation {
                wire["documentation"] = documentation_wire(kind, doc);
            }

            wire
        })
        .collect();

    json!({
        "signatures": signatures,
        "activeSignature": help.active_signature,
        "activeParameter": help.active_parameter,
    })
}

fn command_wire(command: &Command) -> Value {
    json!({ "title": command.title, "command": command.command, "arguments": command.arguments })
}

pub(super) fn code_action_wire(action: &CodeAction) -> Value {
    let mut value = json!({ "title": action.title });

    if let Some(kind) = action.kind {
        value["kind"] = json!(kind);
    }

    if let Some((uri, edits)) = &action.edit {
        let edits: Vec<Value> = edits
            .iter()
            .map(|e| json!({ "range": e.range, "newText": e.new_text }))
            .collect();

        value["edit"] = json!({ "changes": { uri.clone(): edits } });
    }

    if let Some(edit) = &action.snippet_edit {
        value["edit"] = json!({ "documentChanges": [{
            "textDocument": { "uri": edit.uri, "version": null },
            "edits": [{
                "range": edit.range,
                "snippet": { "kind": "snippet", "value": edit.snippet },
            }],
        }] });
    }

    if let Some(command) = &action.command {
        value["command"] = command_wire(command);
    }

    if !action.diagnostics.is_empty() {
        value["diagnostics"] =
            Value::Array(action.diagnostics.iter().map(diagnostic_wire).collect());
    }

    if action.is_preferred {
        value["isPreferred"] = json!(true);
    }

    if let Some(rule) = action.rule {
        value["data"] = json!({ "rule": rule });
    }

    value
}

pub(super) fn code_lens_wire(lens: &CodeLens) -> Value {
    json!({ "range": lens.range, "command": command_wire(&lens.command) })
}

pub(super) fn expansion_wire(expansion: &Expansion) -> Value {
    json!({
        "uri": expansion.uri,
        "kind": expansion.kind,
        "text": expansion.text,
        "source": location_wire(&expansion.source),
    })
}

/// The documentation format a client asked for signature help.
pub(super) fn signature_kind(params: &Value) -> MarkupKind {
    let formats = params
        .pointer(
            "/capabilities/textDocument/signatureHelp/signatureInformation/documentationFormat",
        )
        .and_then(Value::as_array);

    match formats {
        Some(formats) if formats.iter().any(|f| f == "markdown") => MarkupKind::Markdown,
        _ => MarkupKind::PlainText,
    }
}

/// The hover format a client asked for in its `initialize` capabilities.
/// What the server offers; diagnostics are pulled only from a client that asked to.
pub(super) fn capabilities(pull_diagnostics: bool) -> Value {
    let token_types: Vec<&str> = SemanticTokenKind::ALL.iter().map(|k| k.name()).collect();
    let commands: Vec<&str> = ServerCommand::NAMES.iter().map(|(name, _)| *name).collect();
    let mut capabilities = json!({
        "positionEncoding": "utf-16",
        "textDocumentSync": { "openClose": true, "change": 2, "save": true },
        "hoverProvider": true,
        "completionProvider": {
            "resolveProvider": true,
            "triggerCharacters": [".", "#", "\"", "/"],
        },
        "definitionProvider": true,
        "typeDefinitionProvider": true,
        "declarationProvider": true,
        "linkedEditingRangeProvider": true,
        "implementationProvider": true,
        "documentFormattingProvider": true,
        "documentRangeFormattingProvider": true,
        "documentOnTypeFormattingProvider": {
            "firstTriggerCharacter": "}",
            "moreTriggerCharacter": [";"],
        },
        "referencesProvider": true,
        "renameProvider": { "prepareProvider": true },
        "documentHighlightProvider": true,
        "documentSymbolProvider": true,
        "workspaceSymbolProvider": true,
        "foldingRangeProvider": true,
        "documentLinkProvider": { "resolveProvider": false },
        "inlayHintProvider": true,
        "signatureHelpProvider": {
            "triggerCharacters": ["(", ","],
            "retriggerCharacters": [","],
        },
        "codeActionProvider": {
            "codeActionKinds": [
                "quickfix",
                "refactor.extract",
                "refactor.inline",
                "refactor.rewrite",
                crate::lints::FIX_ALL_KIND,
            ]
        },
        "codeLensProvider": { "resolveProvider": false },
        "callHierarchyProvider": true,
        "typeHierarchyProvider": true,
        "selectionRangeProvider": true,
        "executeCommandProvider": { "commands": commands },
        "semanticTokensProvider": {
            "legend": {
                "tokenTypes": token_types,
                "tokenModifiers": TOKEN_MODIFIERS,
            },
            "range": true,
            "full": { "delta": true },
        },
        "experimental": {
            "jai": {
                "analysis": "compiler-source-syntax",
                "compileTimeExecution": false,
                "typeInference": false,
                "filesystemReads": false,
                "moduleSearch": false,
                // `jai/expansion` and `jai-expansion:` documents.
                "expansions": true,
            },
        },
    });

    if pull_diagnostics {
        capabilities["diagnosticProvider"] = json!({
            "identifier": "jai",
            "interFileDependencies": true,
            "workspaceDiagnostics": true,
        });
    }

    capabilities
}

pub(super) fn edit_wire(edit: &crate::TextEdit) -> Value {
    json!({ "range": edit.range, "newText": edit.new_text })
}

pub(super) fn workspace_edit_wire(documents: crate::features::RenameEdits) -> Value {
    let changes: serde_json::Map<String, Value> = documents
        .into_iter()
        .map(|(target, edits)| {
            let edits = array(
                &edits,
                |e| json!({ "range": e.range, "newText": e.new_text }),
            );
            (target, edits)
        })
        .collect();
    json!({ "changes": changes })
}

pub(super) fn hover_kind(params: &Value) -> MarkupKind {
    let formats = params
        .pointer("/capabilities/textDocument/hover/contentFormat")
        .and_then(Value::as_array);

    match formats {
        Some(formats) if formats.iter().any(|f| f == "markdown") => MarkupKind::Markdown,
        _ => MarkupKind::PlainText,
    }
}

pub(super) fn hover_wire(hover: &Hover) -> Value {
    let kind = match hover.contents.kind {
        MarkupKind::PlainText => "plaintext",
        MarkupKind::Markdown => "markdown",
    };

    json!({
        "contents": { "kind": kind, "value": hover.contents.value },
        "range": hover.range,
    })
}

pub(super) fn semantic_tokens_wire(tokens: &[SemanticToken]) -> Vec<u32> {
    let mut data = Vec::with_capacity(tokens.len().saturating_mul(5));
    let mut previous = Position {
        line: 0,
        character: 0,
    };

    for token in tokens {
        let kind = token.kind as u32;
        let line_delta = token.position.line - previous.line;

        data.extend([
            line_delta,
            if line_delta == 0 {
                token.position.character - previous.character
            } else {
                token.position.character
            },
            token.length,
            kind,
            u32::from(token.declaration)
                | (u32::from(token.readonly) << 1)
                | (u32::from(token.expand) << 2)
                | (u32::from(token.documentation) << 3)
                | (u32::from(token.deprecated) << 4)
                | (u32::from(token.test) << 5),
        ]);
        previous = token.position;
    }

    data
}

/// The one edit turning the integer array `old` into `new`: where it starts, how many integers
/// it removes and the integers it puts there (what lies between the common start and end).
pub(super) fn token_edit<'a>(old: &[u32], new: &'a [u32]) -> (usize, usize, &'a [u32]) {
    let (prefix, suffix) = crate::semantic::common_ends(old, new);

    (
        prefix,
        old.len() - prefix - suffix,
        &new[prefix..new.len() - suffix],
    )
}

#[cfg(test)]
mod deprecated_tests {
    use super::*;
    use crate::position::{Position, Range};

    #[test]
    fn each_tag_is_written_from_the_rules_registry_entry() {
        let at = Position {
            line: 0,
            character: 0,
        };
        let make = |code| Diagnostic {
            compiler_code: None,
            range: Range {
                start: at,
                end: at,
            },
            severity: DiagnosticSeverity::Warning,
            code,
            message: "m".into(),
            related: Vec::new(),
        };

        assert_eq!(
            diagnostic_wire(&make(DiagnosticCode::rule("deprecated_use")))["tags"],
            json!([2])
        );
        assert_eq!(
            diagnostic_wire(&make(DiagnosticCode::rule("unreachable_statements")))["tags"],
            json!([1])
        );
        assert!(
            diagnostic_wire(&make(DiagnosticCode::Check))
                .get("tags")
                .is_none()
        );
    }

    #[test]
    fn every_rule_has_a_page_a_source_and_the_tags_its_entry_says() {
        let at = Position {
            line: 0,
            character: 0,
        };

        for info in jaic::lints::lints() {
            let wire = diagnostic_wire(&Diagnostic {
                compiler_code: None,
                range: Range {
                    start: at,
                    end: at,
                },
                severity: DiagnosticSeverity::Warning,
                code: DiagnosticCode::Rule(info),
                message: "m".into(),
                related: Vec::new(),
            });
            let tags = match info.tag {
                Some(jaic::lints::Tag::Unnecessary) => Some(json!([1])),
                Some(jaic::lints::Tag::Deprecated) => Some(json!([2])),
                None => None,
            };

            assert_eq!(wire["code"], info.name, "{}", info.name);
            assert_eq!(wire["source"], info.owner.as_str(), "{}", info.name);
            assert_eq!(wire["codeDescription"]["href"], info.url(), "{}", info.name);
            assert_eq!(wire.get("tags").cloned(), tags, "{}", info.name);
        }
    }

    #[test]
    fn an_inactive_arm_is_a_faded_hint_without_a_code() {
        let at = Position {
            line: 0,
            character: 0,
        };
        let wire = diagnostic_wire(&Diagnostic {
            compiler_code: None,
            range: Range {
                start: at,
                end: at,
            },
            severity: DiagnosticSeverity::Hint,
            code: DiagnosticCode::Inactive,
            message: "not compiled for this target".into(),
            related: Vec::new(),
        });

        assert_eq!(wire["severity"], 4);
        assert_eq!(wire["tags"], json!([1]));
        assert!(wire.get("code").is_none(), "{wire}");
    }

    #[test]
    fn a_faded_finding_is_a_warning_and_other_lints_are_not_faded() {
        let at = Position {
            line: 0,
            character: 0,
        };
        let lint = |rule| Diagnostic {
            compiler_code: None,
            range: Range {
                start: at,
                end: at,
            },
            severity: DiagnosticSeverity::Warning,
            code: DiagnosticCode::rule(rule),
            message: "m".into(),
            related: Vec::new(),
        };

        for rule in ["unused_variable", "unused_import", "unused_note"] {
            let wire = diagnostic_wire(&lint(rule));

            assert_eq!(wire["tags"], json!([1]), "{rule}");
            assert_eq!(wire["severity"], 2, "{rule}");
        }

        for rule in ["unused_result", "redundant_cast", "needless_bool"] {
            assert!(diagnostic_wire(&lint(rule)).get("tags").is_none(), "{rule}");
        }
    }
}
