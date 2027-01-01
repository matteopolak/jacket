//! Which record types and fields of `stdlib/Compiler/contract-records.jai` a set of programs
//! makes the compiler produce.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use jaic::ast::{DeclKind, ExprKind, Stmt, StmtKind};
use jaic::records::{FieldRef, Records};

/// The members of `Code_Node`, which every node record carries.
const NODE_BASE: &str = "Code_Node";

/// What the contract declares and no program has to produce, each with the reason.
const NEVER_PRODUCED: &str = include_str!("never_produced.txt");

/// `Code_Struct -> fields` as the contract declares them.
fn declared() -> BTreeMap<String, BTreeSet<String>> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib/Compiler/contract-records.jai");
    let source = std::fs::read_to_string(path).expect("read contract-records.jai");
    let parsed = jaic::parser::parse_file(jaic::source::FileId(0), &source)
        .expect("parse contract-records.jai");
    let mut out = BTreeMap::new();

    for stmt in &parsed.stmts {
        let StmtKind::Decl(decl) = &stmt.kind else {
            continue;
        };
        let Some(name) = decl.names.first() else {
            continue;
        };
        let name = name.name.as_str();

        if !name.starts_with("Code_") {
            continue;
        }

        if let Some(value) = decl.value.get()
            && let ExprKind::Struct(literal) = &value.kind
        {
            let mut fields = BTreeSet::new();

            members(&literal.body, &mut fields);
            out.insert(name.to_string(), fields);
        }
    }

    out
}

/// The data members written in a struct body. `using #as base` is the embedded node, counted
/// as `Code_Node`; the members of an anonymous union belong to the struct around it.
fn members(body: &[Stmt], out: &mut BTreeSet<String>) {
    for stmt in body {
        let StmtKind::Decl(decl) = &stmt.kind else {
            continue;
        };

        if decl.using {
            if let Some(ty) = decl.ty.as_ref()
                && let ExprKind::Struct(inner) = &ty.kind
            {
                members(&inner.body, out);
            }

            continue;
        }

        if decl.kind == DeclKind::Var {
            out.extend(decl.names.iter().map(|n| n.name.as_str().to_string()));
        }
    }
}

/// What the programs seen so far made the compiler produce.
#[derive(Default)]
pub struct Coverage {
    /// Record types, each with the fields that held something other than zero or nothing.
    produced: BTreeMap<String, BTreeSet<String>>,
}

impl Coverage {
    /// Count every record.
    pub fn add(&mut self, records: &Records) {
        let node = declared().remove(NODE_BASE).unwrap_or_default();

        for (_, record) in records.iter() {
            let name = record.tag.name();

            if !name.starts_with("Code_") {
                continue;
            }

            for slot in 0..record.slot_count() {
                let field = record.slot_name(slot).as_str();
                let filled = match record.slot_value(slot) {
                    FieldRef::Int(v) => v != 0,
                    FieldRef::Ref(r) => r != 0,
                    FieldRef::Str(s) => !s.is_empty(),
                    FieldRef::List(l) => !l.is_empty(),
                };
                // `Code_Node.location` is written as its members.
                let (owner, field) = match field {
                    "enclosing_load" | "l0" | "c0" | "l1" | "c1" => (NODE_BASE, "location"),
                    field if node.contains(field) => (NODE_BASE, field),
                    field => (name, field),
                };

                if filled {
                    self.produced
                        .entry(owner.to_string())
                        .or_default()
                        .insert(field.to_string());
                }
            }

            self.produced.entry(name.to_string()).or_default();
        }

        // Every node is a `Code_Node`.
        self.produced.entry(NODE_BASE.to_string()).or_default();
    }

    /// What the contract declares that was not produced: `Code_X` for a whole record type,
    /// `Code_X.field` for a field of a produced one.
    fn missing(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();

        for (name, fields) in declared() {
            let Some(produced) = self.produced.get(&name) else {
                out.insert(name);
                continue;
            };

            out.extend(
                fields
                    .iter()
                    .filter(|f| !produced.contains(*f))
                    .map(|f| format!("{name}.{f}")),
            );
        }

        out
    }

    /// One line for each way the coverage and the list of what is never produced disagree.
    pub fn problems(&self) -> Vec<String> {
        let mut listed = BTreeMap::new();

        for line in NEVER_PRODUCED.lines() {
            let line = line.trim();

            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            let (what, reason) = line.split_once(' ').unwrap_or((line, ""));

            listed.insert(what.to_string(), reason.trim().to_string());
        }

        let missing = self.missing();
        let mut out: Vec<String> = missing
            .iter()
            .filter(|what| !listed.contains_key(*what))
            .map(|what| format!("never produced, and not on the list: {what}"))
            .collect();

        for (what, reason) in &listed {
            if !missing.contains(what) {
                out.push(format!("on the list but produced or not declared: {what}"));
            }

            if reason.is_empty() {
                out.push(format!("listed without a reason: {what}"));
            }
        }

        out
    }

    /// The counts, for the test's output.
    pub fn summary(&self) -> String {
        let declared = declared();
        let types = declared
            .keys()
            .filter(|n| self.produced.contains_key(*n))
            .count();

        format!(
            "{types} of {} record types produced, {} types and fields missing",
            declared.len(),
            self.missing().len()
        )
    }
}
