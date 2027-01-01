//! Reading exported records, and printing a tree of them for a failure message.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use jaic::records::{FieldRef, Item, RecordTag, Records};

/// The records `id` refers to in `field`: one for a pointer, each element for a list.
pub fn refs(records: &Records, id: i64, field: &str) -> Vec<i64> {
    match records.field(id, field) {
        Some(FieldRef::List(list)) => list
            .iter()
            .filter_map(|item| match item {
                Item::Ref(id) => Some(id),
                _ => None,
            })
            .collect(),
        Some(FieldRef::Ref(id)) if id != 0 => vec![id],
        _ => Vec::new(),
    }
}

/// The record `field` points at, or 0.
pub fn child(records: &Records, id: i64, field: &str) -> i64 {
    match records.field(id, field) {
        Some(FieldRef::Ref(id)) => id,
        _ => 0,
    }
}

/// The string in `field`, or "" when it is not set.
pub fn text<'a>(records: &'a Records, id: i64, field: &str) -> &'a str {
    match records.field(id, field) {
        Some(FieldRef::Str(bytes)) => std::str::from_utf8(bytes).unwrap_or("<not utf-8>"),
        _ => "",
    }
}

/// The number in `field`, or 0 when it is not set.
pub fn int(records: &Records, id: i64, field: &str) -> i64 {
    match records.field(id, field) {
        Some(FieldRef::Int(v)) => v,
        _ => 0,
    }
}

/// The struct name of record `id`.
pub fn tag(records: &Records, id: i64) -> &'static str {
    records.get(id).map_or("<no record>", |r| r.tag.name())
}

/// A type as source text, from its `Type_Info` record.
pub fn type_name(records: &Records, id: i64) -> String {
    type_name_at(records, id, 0)
}

fn type_name_at(records: &Records, id: i64, depth: usize) -> String {
    let Some(record) = records.get(id) else {
        return if id == 0 {
            "<null>".into()
        } else {
            format!("<missing #{id}>")
        };
    };

    if depth > 8 {
        return "...".into();
    }

    let of = |field: &str| type_name_at(records, child(records, id, field), depth + 1);

    match record.tag {
        RecordTag::TypeInfoInteger => {
            let name = text(records, id, "name");

            if !name.is_empty() {
                return name.into();
            }

            let sign = if int(records, id, "signed") != 0 {
                's'
            } else {
                'u'
            };

            format!("{sign}{}", 8 * int(records, id, "runtime_size"))
        }
        RecordTag::TypeInfoFloat => {
            format!("float{}", 8 * int(records, id, "runtime_size"))
        }
        RecordTag::TypeInfoString => "string".into(),
        RecordTag::TypeInfoPointer => format!("*{}", of("pointer_to")),
        RecordTag::TypeInfoArray => {
            let element = of("element_type");

            // `Array_Type`: FIXED, VIEW, RESIZABLE.
            match int(records, id, "array_type") {
                0 => format!("[{}] {element}", int(records, id, "array_count")),
                1 => format!("[] {element}"),
                _ => format!("[..] {element}"),
            }
        }
        RecordTag::TypeInfoProcedure => {
            let list = |field| {
                refs(records, id, field)
                    .iter()
                    .map(|&t| type_name_at(records, t, depth + 1))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let returns = list("return_types");
            let arrow = if returns.is_empty() {
                String::new()
            } else {
                format!(" -> {returns}")
            };

            format!("procedure ({}){arrow}", list("argument_types"))
        }
        _ => {
            let name = text(records, id, "name");

            if !name.is_empty() {
                return name.into();
            }

            // `Type_Info_Tag`.
            match int(records, id, "type") {
                2 => "bool".into(),
                7 => "void".into(),
                9 => "Any".into(),
                12 => "Type".into(),
                13 => "Code".into(),
                other => format!("<{} tag {other}>", record.tag.name()),
            }
        }
    }
}

/// `root` and what it holds, one field per line, for a failure message.
pub fn dump(records: &Records, root: i64) -> String {
    let mut out = String::new();
    let mut seen = BTreeSet::new();

    dump_into(records, root, 0, &mut seen, &mut out);
    out
}

fn dump_into(records: &Records, id: i64, depth: usize, seen: &mut BTreeSet<i64>, out: &mut String) {
    let Some(record) = records.get(id) else {
        let _ = writeln!(out, "<missing #{id}>");
        return;
    };

    if record.tag.name().starts_with("Type_Info") {
        let _ = writeln!(out, "type {}", type_name(records, id));
        return;
    }

    if !seen.insert(id) {
        let _ = writeln!(out, "-> {} #{id}", record.tag);
        return;
    }

    let _ = write!(out, "{} #{id}", record.tag);

    if record.tag.name().starts_with("Code_") {
        let _ = write!(
            out,
            " @{}:{}-{}:{}",
            int(records, id, "l0"),
            int(records, id, "c0"),
            int(records, id, "l1"),
            int(records, id, "c1"),
        );
    }

    out.push('\n');

    if depth > 24 {
        return;
    }

    let pad = "  ".repeat(depth + 1);

    for slot in 0..record.slot_count() {
        let name = record.slot_name(slot).as_str();

        if matches!(
            name,
            "l0" | "c0" | "l1" | "c1" | "enclosing_load" | "serial"
        ) {
            continue;
        }

        match record.slot_value(slot) {
            FieldRef::Int(v) => {
                let _ = writeln!(out, "{pad}{name}: {v}");
            }
            FieldRef::Str(s) => {
                let _ = writeln!(out, "{pad}{name}: {:?}", String::from_utf8_lossy(s));
            }
            FieldRef::Ref(r) => {
                let _ = write!(out, "{pad}{name}: ");
                dump_into(records, r, depth + 1, seen, out);
            }
            FieldRef::List(list) => {
                if list.is_empty() {
                    continue;
                }

                let _ = writeln!(out, "{pad}{name}:");

                for item in list.iter() {
                    match item {
                        Item::Ref(r) => {
                            let _ = write!(out, "{pad}- ");
                            dump_into(records, r, depth + 1, seen, out);
                        }
                        Item::Int(v) => {
                            let _ = writeln!(out, "{pad}- {v}");
                        }
                        Item::Str(s) => {
                            let _ = writeln!(out, "{pad}- {:?}", String::from_utf8_lossy(&s));
                        }
                    }
                }
            }
        }
    }
}
