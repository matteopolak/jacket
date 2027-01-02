//! The call hierarchy, selection ranges and the semantic tokens of a range.

use jai_language_server::{Position, Range};
use serde_json::{Value, json};

use super::{Cursor, Doc, Server, Token, array, at, from, string, tokens};

/// One procedure of a call hierarchy.
#[derive(Clone, Debug, PartialEq)]
pub struct CallItem {
    pub name: String,
    /// The procedure's header.
    pub detail: String,
    pub uri: String,
    /// The whole declaration.
    pub range: Range,
    /// The name.
    pub selection_range: Range,
    /// The item as sent, which asking for the calls to and from it takes.
    sent: Value,
}

/// The procedure at the other end of some calls, and where those calls are.
#[derive(Debug)]
pub struct Call {
    pub item: CallItem,
    pub from_ranges: Vec<Range>,
}

#[track_caller]
fn call_item(value: &Value) -> CallItem {
    CallItem {
        name: string(&value["name"]),
        detail: value["detail"].as_str().unwrap_or_default().to_owned(),
        uri: string(&value["uri"]),
        range: from(&value["range"]),
        selection_range: from(&value["selectionRange"]),
        sent: value.clone(),
    }
}

impl Server {
    /// The call hierarchy items at `cursor`, none when there is no procedure there.
    #[track_caller]
    pub fn prepare_calls(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<CallItem> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/prepareCallHierarchy", at(doc, position));

        if result.is_null() {
            return Vec::new();
        }

        array(&result).iter().map(call_item).collect()
    }

    /// Who calls `item`.
    #[track_caller]
    pub fn incoming_calls(&mut self, item: &CallItem) -> Vec<Call> {
        self.calls("callHierarchy/incomingCalls", "from", item)
    }

    /// What `item` calls.
    #[track_caller]
    pub fn outgoing_calls(&mut self, item: &CallItem) -> Vec<Call> {
        self.calls("callHierarchy/outgoingCalls", "to", item)
    }

    #[track_caller]
    fn calls(&mut self, method: &str, end: &str, item: &CallItem) -> Vec<Call> {
        let result = self.request(method, json!({ "item": item.sent }));

        array(&result)
            .iter()
            .map(|call| Call {
                item: call_item(&call[end]),
                from_ranges: from(&call["fromRanges"]),
            })
            .collect()
    }

    /// The selection ranges at each of `positions`, each from the innermost out.
    #[track_caller]
    pub fn selection_chains(&mut self, doc: &Doc, positions: &[Position]) -> Vec<Vec<Range>> {
        let result = self.request(
            "textDocument/selectionRange",
            json!({ "textDocument": { "uri": doc.uri }, "positions": positions }),
        );

        array(&result)
            .iter()
            .map(|selection| {
                let mut selection = Some(selection);
                let mut chain = Vec::new();

                while let Some(next) = selection {
                    chain.push(from(&next["range"]));
                    selection = next.get("parent").filter(|parent| !parent.is_null());
                }

                chain
            })
            .collect()
    }

    /// The semantic tokens that start in `range`.
    #[track_caller]
    pub fn semantic_tokens_range(&mut self, doc: &Doc, range: Range) -> Vec<Token> {
        let result = self.request(
            "textDocument/semanticTokens/range",
            json!({ "textDocument": { "uri": doc.uri }, "range": range }),
        );

        tokens(&from::<Vec<u32>>(&result["data"]))
    }
}
