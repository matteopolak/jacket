//! Rules every exported tree keeps, whatever the program: no record is missing where the contract
//! needs one, a node covers the nodes it holds, and no two nodes of a message share a number.

use std::collections::{BTreeMap, BTreeSet};

use jaic::records::{FieldRef, Item, Records};

use super::check::Differences;
use super::export::Export;
use super::tree::{child, int, refs, tag, text};

/// Fields the contract says always point at a node.
const REQUIRED: &[(&str, &[&str])] = &[
    ("Code_Binary_Operator", &["left", "right"]),
    ("Code_Unary_Operator", &["subexpression"]),
    ("Code_Procedure_Call", &["procedure_expression"]),
    ("Code_Argument", &["expression"]),
    ("Code_Cast", &["expression"]),
    ("Code_While", &["condition", "block"]),
    ("Code_For", &["iteration_expression", "block"]),
    ("Code_Defer", &["block"]),
    ("Code_Push_Context", &["to_push", "block"]),
    ("Code_If", &["condition", "then_block"]),
    ("Code_Procedure_Body", &["header", "block"]),
    ("Code_Struct", &["block"]),
    ("Code_Enum", &["block"]),
    ("Code_Directive_Insert", &["expression"]),
    ("Code_Using", &["expression"]),
];

/// Fields that hold a node written inside this one. Notes are not here: they follow the `;`.
const HOLDS: &[&str] = &[
    "left",
    "right",
    "subexpression",
    "procedure_expression",
    "expression",
    "condition",
    "then_block",
    "else_block",
    "block",
    "statements",
    "arguments",
    "returns",
    "type_inst",
    "name",
    "iteration_expression",
    "iteration_expression_right",
    "to_push",
    "target_type",
    "pointer_to",
    "array_element_type",
    "array_dimension",
    "type_valued_expression",
    "array_members",
];

pub fn check(export: &Export, program: &str, out: &mut Differences) {
    let records = &export.records;

    for &message in &export.messages {
        let mut walk = Walk {
            export,
            program,
            out,
            seen: BTreeSet::new(),
            serials: BTreeMap::new(),
            expansions: BTreeSet::new(),
        };

        for list in [
            "declarations",
            "procedure_headers",
            "procedure_bodies",
            "structs",
        ] {
            for item in refs(records, message, list) {
                let node = child(records, item, "expression");

                if export.file_of(node).is_some() {
                    walk.node(node);
                }
            }
        }
    }
}

struct Walk<'a> {
    export: &'a Export,
    program: &'a str,
    out: &'a mut Differences,
    seen: BTreeSet<i64>,
    serials: BTreeMap<i64, i64>,
    /// A macro's expansion holds its arguments, which are written at the macro.
    expansions: BTreeSet<i64>,
}

impl Walk<'_> {
    fn show(&self, id: i64) -> String {
        let records = &self.export.records;
        format!(
            "{} {:?} at {}:{}:{}-{}:{}",
            tag(records, id),
            text(records, id, "name"),
            self.export.file_of(id).unwrap_or("-"),
            int(records, id, "l0"),
            int(records, id, "c0"),
            int(records, id, "l1"),
            int(records, id, "c1"),
        )
    }

    fn report(&mut self, kind: String, id: i64, answers: &str) {
        let detail = format!("{kind}: {} {answers}\n{}", self.show(id), self.program);
        self.out.add(kind, || detail);
    }

    fn node(&mut self, id: i64) {
        let records: &Records = &self.export.records;

        if !self.seen.insert(id) {
            return;
        }

        let Some(record) = records.get(id) else {
            return;
        };
        let name = record.tag.name();

        // Types and messages are not syntax, and the library's nodes are not checked.
        let library =
            child(records, id, "enclosing_load") != 0 && self.export.file_of(id).is_none();

        if !name.starts_with("Code_") || library {
            return;
        }

        let serial = int(records, id, "serial");

        if serial != 0
            && let Some(other) = self.serials.insert(serial, id)
        {
            let answers = format!("has the serial {serial} of {}", self.show(other));
            self.report(format!("{name}.serial shared"), id, &answers);
        }

        if let Some((_, fields)) = REQUIRED.iter().find(|(tag, _)| *tag == name) {
            for field in *fields {
                if child(records, id, field) == 0 {
                    let answers = format!("has a null `{field}`, which the contract fills");
                    self.report(format!("{name}.{field} null"), id, &answers);
                }
            }
        }

        for slot in 0..record.slot_count() {
            let field = record.slot_name(slot).as_str();
            let held: Vec<i64> = match record.slot_value(slot) {
                FieldRef::Ref(0) => continue,
                FieldRef::Ref(child) => vec![child],
                FieldRef::List(list) => list
                    .iter()
                    .filter_map(|item| match item {
                        Item::Ref(child) => Some(child),
                        _ => None,
                    })
                    .collect(),
                _ => continue,
            };

            if field == "macro_expansion_block" {
                self.expansions.extend(&held);
            }

            for held in held {
                if records.get(held).is_none() {
                    let answers = format!("points at no record in `{field}`");
                    self.report(format!("{name}.{field} dangling"), id, &answers);
                    continue;
                }

                if HOLDS.contains(&field) && !self.expansions.contains(&id) {
                    self.covers(id, field, held);
                }

                self.node(held);
            }
        }
    }

    /// A node written in the same file as the one holding it lies within it.
    fn covers(&mut self, id: i64, field: &str, held: i64) {
        let records = &self.export.records;

        if !tag(records, held).starts_with("Code_")
            || int(records, held, "l0") == 0
            || int(records, id, "l0") == 0
            || child(records, id, "enclosing_load") != child(records, held, "enclosing_load")
        {
            return;
        }

        let at = |node, line, column| (int(records, node, line), int(records, node, column));

        if at(held, "l0", "c0") < at(id, "l0", "c0") || at(held, "l1", "c1") > at(id, "l1", "c1") {
            let kind = format!("{}.{field} outside", tag(records, id));
            let answers = format!("does not cover its `{field}`, {}", self.show(held));
            self.report(kind, id, &answers);
        }
    }
}
