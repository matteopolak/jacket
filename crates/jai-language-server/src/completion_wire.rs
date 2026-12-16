//! The wire form of completion lists.
use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};
use serde_json::{Value, json};

use crate::{CompletionItem, CompletionKind, CompletionList, Range};

/// The LSP `CompletionItemKind` of a completion.
pub(crate) fn completion_kind_wire(kind: CompletionKind) -> u32 {
    match kind {
        CompletionKind::Function => 3,
        CompletionKind::Field => 5,
        CompletionKind::Variable => 6,
        CompletionKind::TypeAlias => 7,
        CompletionKind::Module => 9,
        CompletionKind::Enum => 13,
        CompletionKind::Keyword => 14,
        CompletionKind::Snippet => 15,
        CompletionKind::File => 17,
        CompletionKind::Folder => 19,
        CompletionKind::EnumMember => 20,
        CompletionKind::Constant => 21,
        CompletionKind::Struct => 22,
        // An `#asm` mnemonic is an operation, not a language keyword.
        CompletionKind::Instruction => 24,
    }
}

/// A completion list as the protocol writes it, serialized straight to its text: a list holds
/// up to a thousand items, which as a tree of values would be tens of thousands of allocations
/// before the text is even written.
pub(crate) struct CompletionWire<'a>(pub(crate) &'a CompletionList);

impl Serialize for CompletionWire<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(2))?;

        map.serialize_entry("isIncomplete", &self.0.is_incomplete)?;
        map.serialize_entry("items", &Items(&self.0.items))?;
        map.end()
    }
}

struct Items<'a>(&'a [CompletionItem]);

impl Serialize for Items<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(Item))
    }
}

struct Item<'a>(&'a CompletionItem);

impl Serialize for Item<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let item = self.0;
        let mut map = serializer.serialize_map(None)?;

        map.serialize_entry("label", &item.label)?;
        map.serialize_entry("kind", &completion_kind_wire(item.kind))?;
        map.serialize_entry("detail", &item.detail)?;

        if item.deprecated {
            // `CompletionItemTag.Deprecated`
            map.serialize_entry("tags", &[1])?;
        }

        if let Some(doc) = &item.documentation {
            map.serialize_entry(
                "documentation",
                &json!({ "kind": "markdown", "value": doc }),
            )?;
        }

        if let Some(data) = &item.data {
            map.serialize_entry(
                "data",
                &Data {
                    document: &data.document,
                    path: &data.path,
                    offset: data.offset,
                    declaration: data.declaration,
                },
            )?;
        }

        if let Some(description) = &item.label_description {
            map.serialize_entry("labelDetails", &json!({ "description": description }))?;
        }

        if let Some(filter) = &item.filter_text {
            map.serialize_entry("filterText", filter)?;
        }

        if let Some(sort) = &item.sort_text {
            map.serialize_entry("sortText", sort)?;
        }

        if item.preselect {
            map.serialize_entry("preselect", &true)?;
        }

        if !item.additional_edits.is_empty() {
            let edits: Vec<Value> = item
                .additional_edits
                .iter()
                .map(|e| json!({ "range": e.range, "newText": e.new_text }))
                .collect();

            map.serialize_entry("additionalTextEdits", &edits)?;
        }

        // `textEdit` replaces the whole word; `insertText` is for items without a range.
        let text = item.insert_text.as_deref();

        if let Some(range) = &item.replace {
            map.serialize_entry(
                "textEdit",
                &TextEdit {
                    range,
                    new_text: text.unwrap_or(&item.label),
                },
            )?;
        } else if let Some(text) = text {
            map.serialize_entry("insertText", text)?;
        }

        if text.is_some() {
            // 2: snippet syntax (`${1:name}`), 1: plain text.
            let snippet = item.kind == CompletionKind::Snippet || item.snippet;

            map.serialize_entry(
                "insertTextFormat",
                &if snippet {
                    2
                } else {
                    1
                },
            )?;
        }

        if item.trigger_signature_help {
            map.serialize_entry(
                "command",
                &json!({
                    "title": "Trigger Parameter Hints",
                    "command": "editor.action.triggerParameterHints",
                }),
            )?;
        }

        map.end()
    }
}

/// Where an item is declared, read back by `completionItem/resolve`.
#[derive(Serialize)]
struct Data<'a> {
    document: &'a str,
    path: &'a str,
    offset: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    declaration: Option<usize>,
}

/// The edit an item makes, nearly every item's.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TextEdit<'a> {
    range: &'a Range,
    new_text: &'a str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instructions_are_not_keywords() {
        assert_ne!(
            completion_kind_wire(CompletionKind::Instruction),
            completion_kind_wire(CompletionKind::Keyword)
        );
    }
}

#[cfg(test)]
mod deprecated_tests {
    use super::*;

    #[test]
    fn a_deprecated_item_carries_the_deprecated_tag() {
        let item = |deprecated| CompletionItem {
            label: "old".into(),
            deprecated,
            ..CompletionItem::default()
        };
        let list = CompletionList {
            is_incomplete: false,
            items: vec![item(true), item(false)],
        };
        let wire = serde_json::to_value(CompletionWire(&list)).unwrap();

        assert_eq!(wire["items"][0]["tags"], json!([1]));
        assert!(wire["items"][1].get("tags").is_none());
    }
}
