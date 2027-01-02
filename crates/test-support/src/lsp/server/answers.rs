//! What the server answered, read from the wire.

use std::collections::BTreeMap;
use std::fmt::Debug;

use jai_language_server::{Position, Range, SemanticTokenKind};
use serde_json::{Value, json};

use super::{array, from, string};

/// What an answer's text must be.
#[derive(Clone, Copy, Debug)]
pub enum Expect<'a> {
    Is(&'a str),
    StartsWith(&'a str),
    Has(&'a str),
    Lacks(&'a str),
}

impl Expect<'_> {
    fn holds(self, text: &str) -> bool {
        match self {
            Self::Is(expected) => text == expected,
            Self::StartsWith(expected) => text.starts_with(expected),
            Self::Has(expected) => text.contains(expected),
            Self::Lacks(unwanted) => !text.contains(unwanted),
        }
    }
}

/// A hover the server answered.
#[derive(Debug)]
pub struct Hover {
    pub text: String,
    /// `plaintext` or `markdown`.
    pub kind: String,
    pub range: Range,
    pub(super) place: String,
}

impl Hover {
    /// Panics unless the text is all of `expected`.
    #[track_caller]
    pub fn check(&self, expected: &[Expect]) {
        let failed: Vec<&Expect> = expected.iter().filter(|e| !e.holds(&self.text)).collect();

        assert!(
            failed.is_empty(),
            "hover at {}\nexpected: {failed:#?}\nactual:\n{}",
            self.place,
            self.text
        );
    }
}

/// A diagnostic as published.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The `code` on the wire: `check`, `parser`, a lint rule's name.
    pub code: String,
    pub message: String,
    pub range: Range,
    /// 1 error, 2 warning, 3 information, 4 hint.
    pub severity: u8,
    /// `relatedInformation`: the places the message refers to, and what is said of each.
    pub related: Vec<(Location, String)>,
    /// Who reports it.
    pub source: String,
    /// 1 unnecessary, 2 deprecated.
    pub tags: Vec<u8>,
}

/// A range of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub uri: String,
    pub range: Range,
}

/// A replacement of `range` with `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: Range,
    pub text: String,
}

/// `edits` from the last in the document to the first; they must not overlap.
#[track_caller]
pub(super) fn from_the_end(edits: &[Edit]) -> Vec<&Edit> {
    let key = |at: Position| (at.line, at.character);
    let mut sorted: Vec<&Edit> = edits.iter().collect();

    sorted.sort_by_key(|edit| (key(edit.range.start), key(edit.range.end)));

    for pair in sorted.windows(2) {
        assert!(
            key(pair[0].range.end) <= key(pair[1].range.start),
            "overlapping edits: {edits:?}"
        );
    }

    sorted.reverse();
    sorted
}

/// `text` with `edits`, whose columns are UTF-16 units, made to it.
#[must_use]
#[track_caller]
pub fn applied(text: &str, edits: &[Edit]) -> String {
    let byte = |at: Position| {
        crate::lsp::text_in_range(
            text,
            Range {
                start: Position {
                    line: 0,
                    character: 0,
                },
                end: at,
            },
        )
        .len()
    };
    let mut out = text.to_owned();

    for edit in from_the_end(edits) {
        out.replace_range(byte(edit.range.start)..byte(edit.range.end), &edit.text);
    }

    out
}

/// One item of a completion list.
#[derive(Clone, Debug)]
pub struct Item {
    pub label: String,
    /// `CompletionItemKind` on the wire.
    pub kind: u8,
    pub detail: String,
    /// The documentation, when the item carries it.
    pub documentation: Option<String>,
    /// What accepting writes, when that isn't the label.
    pub insert: Option<String>,
    /// What accepting replaces.
    pub replace: Option<Range>,
    /// The module an auto-import comes from.
    pub label_description: Option<String>,
    pub sort_text: Option<String>,
    pub filter_text: Option<String>,
    /// `insert` is a snippet.
    pub snippet: bool,
    /// Accepting asks the client for signature help.
    pub asks_signature_help: bool,
    pub preselect: bool,
    pub deprecated: bool,
    /// Edits elsewhere, made when the item is accepted.
    pub additional_edits: Vec<Edit>,
    /// The item as sent, for `completionItem/resolve`.
    pub(super) sent: Value,
}

impl Item {
    /// The item with no documentation, so that resolving it must read it.
    #[must_use]
    pub fn undocumented(&self) -> Item {
        let mut item = self.clone();

        item.documentation = None;

        if let Some(sent) = item.sent.as_object_mut() {
            sent.remove("documentation");
        }

        item
    }

    /// The item as the server sent it, for what no field here holds.
    #[must_use]
    pub fn sent(&self) -> &Value {
        &self.sent
    }
}

/// A completion list.
#[derive(Debug)]
pub struct Completion {
    pub items: Vec<Item>,
    pub is_incomplete: bool,
    pub(super) place: String,
}

impl Completion {
    #[must_use]
    pub fn labels(&self) -> Vec<&str> {
        self.items.iter().map(|item| item.label.as_str()).collect()
    }

    /// The first item labelled `label`.
    #[must_use]
    pub fn find(&self, label: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.label == label)
    }

    /// The first item labelled `label`, which must be offered.
    #[must_use]
    #[track_caller]
    pub fn item(&self, label: &str) -> &Item {
        self.find(label).unwrap_or_else(|| {
            panic!(
                "completion at {}\n`{label}` is not offered: {:?}",
                self.place,
                self.labels()
            )
        })
    }

    /// Panics unless every one of `offered` is a label and none of `absent` is.
    #[track_caller]
    pub fn check(&self, offered: &[&str], absent: &[&str]) {
        let labels = self.labels();
        let missing: Vec<&&str> = offered.iter().filter(|l| !labels.contains(l)).collect();
        let unwanted: Vec<&&str> = absent.iter().filter(|l| labels.contains(l)).collect();

        assert!(
            missing.is_empty() && unwanted.is_empty(),
            "completion at {}\nnot offered: {missing:?}\noffered but shouldn't be: {unwanted:?}\n\
             actual: {labels:?}",
            self.place
        );
    }
}

/// An answer to signature help.
#[derive(Debug)]
pub struct SignatureHelp {
    pub signatures: Vec<Signature>,
    pub active_signature: usize,
    pub active_parameter: usize,
}

#[derive(Debug)]
pub struct Signature {
    pub label: String,
    pub documentation: Option<String>,
    /// The label of each parameter, in order.
    pub parameters: Vec<String>,
    /// The documentation of each parameter, in order.
    pub parameter_docs: Vec<Option<String>>,
}

/// One semantic token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub position: Position,
    pub length: u32,
    pub kind: SemanticTokenKind,
    /// The modifiers, as bits in the order of the legend's `tokenModifiers`.
    pub modifiers: u32,
}

impl Token {
    #[must_use]
    pub fn readonly(&self) -> bool {
        self.modifiers & 2 != 0
    }

    /// Whether the modifier the legend names `name` is set.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        let bit = jai_language_server::TOKEN_MODIFIERS
            .iter()
            .position(|modifier| *modifier == name)
            .unwrap_or_else(|| panic!("no token modifier {name:?}"));

        self.modifiers & (1 << bit) != 0
    }
}

/// One entry of a document's outline.
#[derive(Debug)]
pub struct Symbol {
    pub name: String,
    pub detail: String,
    /// `SymbolKind` on the wire.
    pub kind: u8,
    /// The whole declaration.
    pub range: Range,
    /// The name.
    pub selection_range: Range,
    pub children: Vec<Symbol>,
}

/// One code lens: the command it offers over a range.
#[derive(Debug)]
pub struct Lens {
    pub range: Range,
    pub title: String,
    pub command: String,
    pub arguments: Vec<Value>,
}

/// The text a metaprogram generated (`jai/expansion`).
#[derive(Debug)]
pub struct Expansion {
    /// What made the text: `insert`, ...
    pub kind: String,
    pub uri: String,
    pub text: String,
}

/// One type of a type hierarchy.
#[derive(Debug, PartialEq)]
pub struct TypeItem {
    pub name: String,
    pub selection_range: Range,
    /// The item as sent, which asking for the types around it takes.
    pub(super) sent: Value,
}

/// The items of a type hierarchy answer, which is `null` when there are none.
#[track_caller]
pub(super) fn type_items(value: &Value) -> Vec<TypeItem> {
    if value.is_null() {
        return Vec::new();
    }

    array(value)
        .iter()
        .map(|item| TypeItem {
            name: string(&item["name"]),
            selection_range: from(&item["selectionRange"]),
            sent: item.clone(),
        })
        .collect()
}

/// One code action.
#[derive(Debug)]
pub struct Action {
    pub title: String,
    pub kind: Option<String>,
    pub preferred: bool,
    /// The lint rule it fixes.
    pub rule: Option<String>,
    /// The diagnostics it resolves.
    pub diagnostics: Vec<Diagnostic>,
    /// Its edits, by document URI.
    pub edits: BTreeMap<String, Vec<Edit>>,
    /// The action as sent, for its command and snippet edits.
    pub sent: Value,
}

#[track_caller]
pub(super) fn signature_help(value: &Value) -> SignatureHelp {
    let documentation = |value: &Value| value["documentation"]["value"].as_str().map(str::to_owned);

    SignatureHelp {
        signatures: array(&value["signatures"])
            .iter()
            .map(|signature| Signature {
                label: string(&signature["label"]),
                documentation: documentation(signature),
                parameters: array(&signature["parameters"])
                    .iter()
                    .map(|parameter| string(&parameter["label"]))
                    .collect(),
                parameter_docs: array(&signature["parameters"])
                    .iter()
                    .map(documentation)
                    .collect(),
            })
            .collect(),
        active_signature: from(&value["activeSignature"]),
        active_parameter: from(&value["activeParameter"]),
    }
}

/// The tokens `data` encodes, each relative to the one before it.
pub(super) fn tokens(data: &[u32]) -> Vec<Token> {
    let mut position = Position {
        line: 0,
        character: 0,
    };

    data.as_chunks::<5>()
        .0
        .iter()
        .map(|token| {
            if token[0] > 0 {
                position.line += token[0];
                position.character = 0;
            }

            position.character += token[1];
            Token {
                position,
                length: token[2],
                kind: SemanticTokenKind::ALL[token[3] as usize],
                modifiers: token[4],
            }
        })
        .collect()
}

#[track_caller]
pub(super) fn symbol(value: &Value) -> Symbol {
    Symbol {
        name: string(&value["name"]),
        detail: value["detail"].as_str().unwrap_or_default().to_owned(),
        kind: from(&value["kind"]),
        range: from(&value["range"]),
        selection_range: from(&value["selectionRange"]),
        children: value["children"]
            .as_array()
            .into_iter()
            .flatten()
            .map(symbol)
            .collect(),
    }
}

/// The `changes` of a workspace edit.
#[track_caller]
pub(super) fn changes(value: &Value) -> BTreeMap<String, Vec<Edit>> {
    value["changes"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(uri, edits)| {
            let edits = array(edits).iter().map(|edit| Edit {
                range: from(&edit["range"]),
                text: string(&edit["newText"]),
            });

            (uri.clone(), edits.collect())
        })
        .collect()
}

#[track_caller]
pub(super) fn action(value: &Value) -> Action {
    Action {
        title: string(&value["title"]),
        kind: value["kind"].as_str().map(str::to_owned),
        preferred: value["isPreferred"] == true,
        rule: value["data"]["rule"].as_str().map(str::to_owned),
        diagnostics: value["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .map(diagnostic)
            .collect(),
        edits: changes(&value["edit"]),
        sent: value.clone(),
    }
}

#[track_caller]
pub(super) fn location(value: &Value) -> Location {
    Location {
        uri: string(&value["uri"]),
        range: from(&value["range"]),
    }
}

#[track_caller]
pub(super) fn diagnostic(value: &Value) -> Diagnostic {
    Diagnostic {
        code: value["code"].as_str().unwrap_or_default().to_owned(),
        message: string(&value["message"]),
        range: from(&value["range"]),
        severity: from(&value["severity"]),
        related: value["relatedInformation"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|related| (location(&related["location"]), string(&related["message"])))
            .collect(),
        source: value["source"].as_str().unwrap_or_default().to_owned(),
        tags: value["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .map(from::<u8>)
            .collect(),
    }
}

#[track_caller]
pub(super) fn text_edit(value: &Value) -> Edit {
    Edit {
        range: from(&value["range"]),
        text: string(&value["newText"]),
    }
}

#[track_caller]
pub(super) fn item(value: &Value) -> Item {
    let optional = |value: &Value| value.as_str().map(str::to_owned);
    let replacing = value.get("textEdit").map(text_edit);

    Item {
        label: string(&value["label"]),
        kind: from(&value["kind"]),
        detail: optional(&value["detail"]).unwrap_or_default(),
        documentation: optional(&value["documentation"]["value"]),
        insert: match &replacing {
            Some(edit) => Some(edit.text.clone()),
            None => optional(&value["insertText"]),
        }
        .filter(|text| *text != string(&value["label"])),
        replace: replacing.map(|edit| edit.range),
        label_description: optional(&value["labelDetails"]["description"]),
        sort_text: optional(&value["sortText"]),
        filter_text: optional(&value["filterText"]),
        snippet: value["insertTextFormat"] == 2,
        asks_signature_help: !value["command"].is_null(),
        preselect: value["preselect"] == true,
        deprecated: value["tags"]
            .as_array()
            .is_some_and(|t| t.contains(&json!(1))),
        additional_edits: value["additionalTextEdits"]
            .as_array()
            .into_iter()
            .flatten()
            .map(text_edit)
            .collect(),
        sent: value.clone(),
    }
}
