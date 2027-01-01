//! What is reported for a declaration does not depend on the order declarations are written in,
//! or on other code being there.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use jaic::records::{FieldRef, Item, Records};

use super::check::{Differences, listing};
use super::export::{Export, Files};
use super::tree::{child, int, refs, tag, text, type_name};

/// Fields that differ with where a node is written, or point back up or elsewhere.
const LEFT_OUT: &[&str] = &[
    "l0",
    "c0",
    "l1",
    "c1",
    "enclosing_load",
    "serial",
    "parent",
    "belongs_to_struct",
    "owning_statement",
    "header",
    "overloads",
];

/// `id` without its positions and numbers.
fn canonical(records: &Records, id: i64, seen: &mut BTreeSet<i64>, depth: usize, out: &mut String) {
    let Some(record) = records.get(id) else {
        out.push_str("<none>\n");
        return;
    };
    let name = record.tag.name();

    if name.starts_with("Type_Info") {
        let _ = writeln!(out, "{}", type_name(records, id));
        return;
    }

    if !seen.insert(id) || depth > 24 {
        let _ = writeln!(out, "again {name} {:?}", text(records, id, "name"));
        return;
    }

    let _ = writeln!(out, "{name}");

    for slot in 0..record.slot_count() {
        let field = record.slot_name(slot).as_str();

        if LEFT_OUT.contains(&field) {
            continue;
        }

        let pad = " ".repeat(depth + 1);

        match record.slot_value(slot) {
            FieldRef::Int(v) => {
                let _ = writeln!(out, "{pad}{field}: {v}");
            }
            FieldRef::Str(s) => {
                let _ = writeln!(out, "{pad}{field}: {:?}", String::from_utf8_lossy(s));
            }
            // A name says which declaration it means; the declaration is compared on its own.
            FieldRef::Ref(other) if field == "resolved_declaration" => {
                let _ = writeln!(out, "{pad}{field}: {:?}", text(records, other, "name"));
            }
            FieldRef::Ref(other) => {
                let _ = write!(out, "{pad}{field}: ");
                canonical(records, other, seen, depth + 1, out);
            }
            FieldRef::List(list) => {
                for item in list.iter() {
                    let _ = write!(out, "{pad}{field}[]: ");

                    match item {
                        Item::Ref(other) => canonical(records, other, seen, depth + 1, out),
                        _ => out.push_str("<value>\n"),
                    }
                }
            }
        }
    }
}

/// Every top-level item of the export, by what it is and its name.
fn items(export: &Export) -> BTreeMap<String, Vec<String>> {
    let records = &export.records;
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for list in ["declarations", "procedure_bodies"] {
        for node in export.own(list) {
            let named = match tag(records, node) {
                "Code_Procedure_Body" => child(records, node, "header"),
                _ => node,
            };
            // A polymorph's own body is not checked: only its instances, among the bodies, say
            // anything.
            let value = child(records, node, "expression");

            if list == "declarations" && int(records, value, "procedure_flags") & 0x4 != 0 {
                continue;
            }

            let mut key = format!("{list} {}", text(records, named, "name"));

            // Instances of one polymorph differ in their argument types.
            if list == "procedure_bodies" {
                for argument in refs(records, named, "arguments") {
                    let _ = write!(
                        key,
                        " {}",
                        type_name(records, child(records, argument, "type"))
                    );
                }
            }

            let mut dump = String::new();
            canonical(records, node, &mut BTreeSet::new(), 0, &mut dump);
            out.entry(key).or_default().push(dump);
        }
    }

    for dumps in out.values_mut() {
        dumps.sort();
        dumps.dedup();
    }

    out
}

/// The first line two dumps differ in, with the lines that lead to it.
fn first_difference(a: &str, b: &str) -> String {
    let lines: Vec<&str> = a.lines().collect();
    let other: Vec<&str> = b.lines().collect();
    let at = lines
        .iter()
        .zip(&other)
        .position(|(x, y)| x != y)
        .unwrap_or_else(|| lines.len().min(other.len()));
    let from = at.saturating_sub(6);

    format!(
        "{}\n  here `{}`, there `{}`",
        lines[from.saturating_sub(30)..at].join("\n"),
        lines.get(at).unwrap_or(&"<end>"),
        other.get(at).unwrap_or(&"<end>")
    )
}

/// Compare the export of `files` with that of `moved`: the same declarations in another order,
/// with unrelated ones added.
pub fn check(export: &Export, files: &Files, moved: &Files, out: &mut Differences) {
    let other = match super::export::export(moved) {
        Ok(other) => other,
        Err(error) => {
            out.add("order.does not compile", || {
                format!("order.does not compile: {error}\n{}", listing(moved))
            });
            return;
        }
    };
    let there = items(&other);

    for (key, dumps) in items(export) {
        let found = there.get(&key);

        if found == Some(&dumps) {
            continue;
        }

        let kind = if key.starts_with("declarations") {
            "order.declaration"
        } else {
            "order.body"
        };
        let detail = match found {
            None => "is not reported".to_string(),
            Some(found) => first_difference(&dumps[0], &found[0]),
        };

        out.add(kind, || {
            format!(
                "{kind}: `{key}` differs when the declarations move\n{detail}\n{}moved\n{}",
                listing(files),
                listing(moved)
            )
        });
    }
}
