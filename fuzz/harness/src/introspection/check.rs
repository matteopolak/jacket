//! Comparing what the compiler exports for a generated program with what the generator wrote and
//! with what the program prints when it runs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use jaic::records::RecordTag;
use jaic::records::{FieldRef, Records};

use super::export::{Export, Files};
use super::generate::{FILES, Program};
use super::model::{Expect, Id, Part, Place, Span, Tree, WRITTEN_FLAGS};
use super::tree::{child, int, refs, tag, text, type_name};

/// One difference: what it is about, and the node and both answers.
#[derive(Clone, Debug)]
pub struct Difference {
    /// `Code_X.field`, or the name of a whole-tree rule.
    pub kind: String,
    pub detail: String,
}

/// The differences a program shows, one of each kind.
#[derive(Default, Debug)]
pub struct Differences {
    pub found: BTreeMap<String, String>,
}

impl Differences {
    pub(super) fn add(&mut self, kind: impl Into<String>, detail: impl FnOnce() -> String) {
        self.found.entry(kind.into()).or_insert_with(detail);
    }
}

/// Fields every node has, checked apart from the others, and back references.
const NOT_PLAIN: &[&str] = &[
    "kind",
    "l0",
    "c0",
    "l1",
    "c1",
    "enclosing_load",
    "serial",
    "type",
    "node_flags",
    "parent",
    "belongs_to_struct",
    "owning_statement",
    "header",
    "constants_block",
];

/// Bits of a field that the source text decides. Left out are the float bits whose threshold the
/// contract does not state (`DEFAULTS_TO_FLOAT64`, `SIGNIFICANT_DIGITS`).
fn mask(tag: &str, field: &str) -> i64 {
    match (tag, field) {
        ("Code_Literal", "value_flags") => 0x2E7,
        _ => -1,
    }
}

/// `Code_Node.Kind` as the contract declares it: a kind is named like its struct.
fn kind_of(tag: &str) -> Option<i64> {
    const CONTRACT: &str = include_str!("../../../../stdlib/Compiler/contract-records.jai");
    let name = tag.strip_prefix("Code_")?.to_ascii_uppercase();
    let node = &CONTRACT[CONTRACT.find("\nCode_Node :: struct")?..];
    let kinds = &node[node.find("Kind :: enum")?..];
    let kinds = &kinds[..kinds.find('}')?];

    kinds.lines().find_map(|line| {
        let (found, value) = line.trim().split_once(" :: ")?;
        (found == name)
            .then(|| value.trim_end_matches(';').parse().ok())
            .flatten()
    })
}

struct Checker<'a> {
    export: &'a Export,
    files: &'a Files,
    /// The nodes holding the node being compared, innermost last.
    holders: Vec<Id>,
    /// The blocks around the node being compared: the expected one and what was reported.
    blocks: Vec<(Id, i64)>,
    tree: &'a Tree,
    program: &'a str,
    out: Differences,
    seen: BTreeSet<Id>,
    /// Type of `T` in the body being compared, when it is an instance.
    subst: Option<String>,
    /// Call site number to the procedures and argument types exported for it.
    calls: BTreeMap<i64, BTreeSet<String>>,
    /// Traced declaration to the types exported for it.
    types: BTreeMap<Id, BTreeSet<String>>,
    /// Procedure number by where its body's block starts.
    bodies: BTreeMap<(usize, i64, i64), usize>,
    /// Traced declarations.
    traced: BTreeSet<Id>,
}

impl Checker<'_> {
    fn records(&self) -> &Records {
        &self.export.records
    }

    fn start(&self, id: i64) -> (i64, i64) {
        (int(self.records(), id, "l0"), int(self.records(), id, "c0"))
    }

    /// The index in `FILES` of the file `id` was read from, and where it starts.
    fn place(&self, id: i64) -> (usize, i64, i64) {
        let file = self.export.file_of(id).unwrap_or_default();
        let file = FILES.iter().position(|f| *f == file).unwrap_or(FILES.len());
        let (l0, c0) = self.start(id);
        (file, l0, c0)
    }

    fn describe(&self, node: Id) -> String {
        let text = self.tree.text(node);
        let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let short: String = text.chars().take(60).collect();

        match self.tree.nodes[node].span {
            Some(span) => format!(
                "`{short}` at {}:{}-{}:{}",
                span.l0, span.c0, span.l1, span.c1
            ),
            None => format!("`{short}`"),
        }
    }

    fn differ(
        &mut self,
        node: Id,
        what: &str,
        expected: impl std::fmt::Display,
        got: impl std::fmt::Display,
    ) {
        let kind = self.kind(node, what);
        let at = self.describe(node);
        let program = self.program;
        self.out.add(kind.clone(), || {
            format!("{kind} of {at}: expected {expected}, the compiler reports {got}\n{program}")
        });
    }

    /// What a difference is about; code that never runs is kept apart.
    fn kind(&self, node: Id, what: &str) -> String {
        let node = &self.tree.nodes[node];
        let dead = if node.dead {
            " under a constant condition"
        } else {
            ""
        };
        format!("{}.{what}{dead}", node.tag)
    }

    /// A record as a short answer in a message.
    fn show(&self, id: i64) -> String {
        if id == 0 {
            return "null".into();
        }

        let (l0, c0) = self.start(id);
        let name = text(self.records(), id, "name");
        format!(
            "{} {name:?} at {l0}:{c0}-{}:{}",
            tag(self.records(), id),
            int(self.records(), id, "l1"),
            int(self.records(), id, "c1")
        )
    }

    fn compare(&mut self, node: Id, actual: i64) {
        let expected = &self.tree.nodes[node];

        if actual == 0 {
            let tag = expected.tag;
            self.differ(node, "missing", tag, "null");
            self.skip(node);
            return;
        }

        let got_tag = tag(self.records(), actual);

        if got_tag != expected.tag {
            let tag = expected.tag;
            self.differ(node, "tag", tag, got_tag);
            self.skip(node);
            return;
        }

        self.seen.insert(node);

        if let Some(span) = expected.span {
            let file = self
                .export
                .file_of(actual)
                .unwrap_or("no file of the program");

            if file != FILES[span.file] {
                let file = file.to_string();
                self.differ(node, "enclosing_load", FILES[span.file], file);
            }

            let (a, b) = self.start(actual);
            let (c, d) = (
                int(self.records(), actual, "l1"),
                int(self.records(), actual, "c1"),
            );

            if !self.in_place(node, span, (a, b), (c, d)) {
                self.differ(
                    node,
                    "position",
                    format!("{}:{}-{}:{}", span.l0, span.c0, span.l1, span.c1),
                    format!("{a}:{b}-{c}:{d}"),
                );
            }
        }

        if expected.opaque {
            return;
        }

        let got_type = child(self.records(), actual, "type");
        let got_type = (got_type != 0).then(|| type_name(self.records(), got_type));

        if self.traced.contains(&node)
            && let Some(ty) = &got_type
        {
            self.types.entry(node).or_default().insert(ty.clone());
        }

        let wanted_type = match expected.ty.as_deref() {
            Some("$T") => self.subst.clone(),
            other => other.map(str::to_string),
        };

        if let Some(wanted) = wanted_type {
            let got = got_type.unwrap_or_else(|| "no type".into());

            if got != wanted {
                let what = if got == "no type" {
                    "untyped"
                } else {
                    "type"
                };
                self.differ(node, what, wanted, got);
            }
        }

        if let Some(kind) = kind_of(expected.tag) {
            let got = int(self.records(), actual, "kind");

            if got != kind {
                self.differ(node, "kind", kind, got);
            }
        }

        if expected.tag != "Code_Argument" {
            let flags = int(self.records(), actual, "node_flags") & WRITTEN_FLAGS;

            if flags != expected.flags {
                let wanted = expected.flags;
                self.differ(node, "node_flags", wanted, flags);
            }
        }

        let tree = self.tree;
        let block = tree.nodes[node].tag == "Code_Block";

        if block {
            self.links(node, actual);
            self.blocks.push((node, actual));
        }

        for (field, expect) in &tree.nodes[node].fields {
            self.holders.push(node);
            self.compare_field(node, actual, field, expect);
            self.holders.pop();
        }

        if block {
            self.blocks.pop();
        }

        let Some(record) = self.export.records.get(actual) else {
            return;
        };
        let mut unexpected = Vec::new();

        for slot in 0..record.slot_count() {
            let name = record.slot_name(slot).as_str();

            if name.starts_with("__") || NOT_PLAIN.contains(&name) {
                continue;
            }

            if tree.nodes[node].fields.iter().any(|(f, _)| *f == name) {
                continue;
            }

            let mask = mask(tree.nodes[node].tag, name);
            let set = match record.slot_value(slot) {
                FieldRef::Int(v) => (v & mask != 0).then(|| v.to_string()),
                FieldRef::Str(s) => {
                    (!s.is_empty()).then(|| format!("{:?}", String::from_utf8_lossy(s)))
                }
                FieldRef::Ref(id) => (id != 0).then(|| self.show(id)),
                FieldRef::List(list) => (!list.is_empty()).then(|| format!("{} items", list.len())),
            };

            if let Some(value) = set {
                unexpected.push((name, value));
            }
        }

        for (name, value) in unexpected {
            self.differ(node, name, "nothing", value);
        }

        if tree.nodes[node].tag == "Code_Procedure_Call" {
            self.record_call(actual);
        }
    }

    /// A block says which block is around it, which struct it is the body of and which node it
    /// is the body of.
    fn links(&mut self, node: Id, actual: i64) {
        let records = &self.export.records;
        let parent = child(records, actual, "parent");
        let outer = self.blocks.last().map(|&(_, id)| id);

        // The `#code` block is read on its own or as part of its surroundings: either is said.
        let quoted = self
            .holders
            .last()
            .is_some_and(|&h| self.tree.nodes[h].tag == "Code_Directive_Code");
        let same_place = |a: i64, b: i64| self.place(a) == self.place(b);
        let right = match outer {
            None => parent == 0,
            Some(outer) => parent != 0 && same_place(parent, outer) || quoted && parent == 0,
        };

        if !right {
            let (wanted, got) = (self.show(outer.unwrap_or(0)), self.show(parent));
            self.differ(node, "parent", wanted, got);
        }

        let holder = self.holders.last().map(|&h| self.tree.nodes[h].tag);
        let owner = child(records, actual, "owning_statement");
        let owner = (owner != 0).then(|| tag(records, owner));
        let wanted: &[Option<&str>] = match holder {
            Some("Code_If") => &[Some("Code_If")],
            Some("Code_Case") => &[Some("Code_Case")],
            Some("Code_While") => &[Some("Code_While")],
            Some("Code_For") => &[Some("Code_For")],
            // Not among the bodies the contract lists.
            Some("Code_Defer") => &[Some("Code_Defer")],
            Some("Code_Push_Context") => &[Some("Code_Push_Context")],
            None | Some("Code_Procedure_Header") => &[Some("Code_Procedure_Body")],
            Some("Code_Enum") => &[None, Some("Code_Enum")],
            _ => &[None],
        };

        if !wanted.contains(&owner) {
            let got = owner.unwrap_or("null");
            self.differ(node, "owning_statement", format!("{wanted:?}"), got);
        }

        let belongs = child(self.records(), actual, "belongs_to_struct") != 0;
        let of_struct = holder == Some("Code_Struct");

        if belongs != of_struct {
            self.differ(node, "belongs_to_struct", of_struct, belongs);
        }
    }

    fn compare_field(&mut self, node: Id, actual: i64, field: &str, expect: &Expect) {
        let tree = self.tree;
        let records = &self.export.records;

        match expect {
            Expect::Int(wanted) => {
                let mask = mask(tree.nodes[node].tag, field);
                let got = int(records, actual, field) & mask;

                if got != *wanted & mask {
                    self.differ(node, field, wanted, got);
                }
            }
            Expect::Bits(wanted, bits) => {
                let got = int(records, actual, field) & bits;

                if got != *wanted {
                    self.differ(node, field, wanted, got);
                }
            }
            Expect::Str(wanted) => {
                let got = text(records, actual, field);

                if got != wanted {
                    let (wanted, got) = (format!("{wanted:?}"), format!("{got:?}"));
                    self.differ(node, field, wanted, got);
                }
            }
            Expect::Node(wanted) => {
                let got = child(records, actual, field);
                self.compare(*wanted, got);
            }
            Expect::TypeAt(at, wanted) => {
                let item = match records.field(actual, field) {
                    Some(FieldRef::List(list)) => match list.get(*at) {
                        Some(jaic::records::Item::Ref(id)) => id,
                        _ => 0,
                    },
                    _ => 0,
                };
                let ty = if item == 0 {
                    0
                } else {
                    child(records, item, "type")
                };
                let got = match ty {
                    0 => "no type".to_string(),
                    ty => type_name(records, ty),
                };

                if got != *wanted {
                    self.differ(node, field, format!("entry {at} of type {wanted}"), got);
                }
            }
            Expect::Nodes(wanted) => {
                let got = match records.field(actual, field) {
                    Some(FieldRef::List(list)) => list
                        .iter()
                        .map(|item| match item {
                            jaic::records::Item::Ref(id) => id,
                            _ => 0,
                        })
                        .collect(),
                    _ => Vec::new(),
                };

                if got.len() != wanted.len() {
                    let shown: Vec<String> = got.iter().map(|&id| self.show(id)).collect();
                    let sources: Vec<String> = wanted.iter().map(|&n| self.describe(n)).collect();
                    self.differ(
                        node,
                        field,
                        format!("{} items {sources:?}", wanted.len()),
                        format!("{} items {shown:?}", got.len()),
                    );

                    // Already reported: its elements are not also missing.
                    for &item in wanted {
                        self.skip(item);
                    }

                    return;
                }

                for (&wanted, got) in wanted.iter().zip(got) {
                    self.compare(wanted, got);
                }
            }
            Expect::Same(wanted) => {
                let got = child(records, actual, field);
                let wanted_node = &tree.nodes[*wanted];
                let same = got != 0
                    && tag(records, got) == wanted_node.tag
                    && wanted_node.span.is_none_or(|span| {
                        // Where it ends: a wrong start is reported where the node is compared.
                        let end = (int(records, got, "l1"), int(records, got, "c1"));
                        self.in_place(*wanted, span, (span.l0, span.c0), end)
                    });

                if !same {
                    let (wanted, got) = (self.describe(*wanted), self.show(got));
                    self.differ(node, field, wanted, got);
                }
            }
            Expect::Decl(wanted) => {
                let got = child(records, actual, field);
                let decl = &tree.nodes[*wanted];
                let same = got != 0
                    && text(records, got, "name") == decl.name
                    && decl
                        .span
                        .is_none_or(|span| self.start(got) == (span.l0, span.c0));

                if !same {
                    let (wanted, got) = (self.describe(*wanted), self.show(got));
                    self.differ(node, field, format!("the declaration {wanted}"), got);
                }
            }
            Expect::Tag(wanted) => {
                let got = child(records, actual, field);

                if got == 0 || tag(records, got) != *wanted {
                    let got = self.show(got);
                    self.differ(node, field, wanted, got);
                }
            }
            Expect::Skip => {}
        }
    }

    /// What the export says a numbered call reaches.
    fn record_call(&mut self, actual: i64) {
        let records = &self.export.records;
        let arguments = refs(records, actual, "arguments_sorted");
        let Some(&site) = arguments.first() else {
            return;
        };
        let site = int(records, site, "_s64");
        let header = child(records, actual, "resolved_procedure_expression");

        if header == 0 {
            return;
        }

        let block = child(records, child(records, header, "body_or_null"), "block");
        let procedure = self
            .bodies
            .get(&self.place(block))
            .map_or_else(|| self.show(header), ToString::to_string);
        let mut reached = procedure;

        for &argument in refs(records, header, "arguments").iter().skip(1) {
            let _ = write!(
                reached,
                " {}",
                type_name(records, child(records, argument, "type"))
            );
        }

        self.calls.entry(site).or_default().insert(reached);
    }

    /// Compare every top-level declaration and every procedure body.
    fn program(&mut self, program: &Program, stdout: &str) {
        let export = self.export;

        for &(uid, _, body) in &program.procs {
            let span = self.tree.nodes[body].span.expect("a body is written");
            self.bodies.insert((span.file, span.l0, span.c0), uid);
        }

        let declarations = export.own("declarations");

        for &node in &program.top {
            let span = self.tree.nodes[node]
                .span
                .expect("a declaration is written");
            let found = declarations
                .iter()
                .copied()
                .find(|&id| self.place(id) == (span.file, span.l0, span.c0));

            match found {
                Some(id) => self.compare(node, id),
                None => {
                    self.differ(node, "unlisted", "a typechecked declaration", "none");
                    self.skip(node);
                }
            }
        }

        let bodies = export.own("procedure_bodies");

        for &(uid, header, body) in &program.procs {
            let span = self.tree.nodes[body].span.expect("a body is written");
            let found: Vec<i64> = bodies
                .iter()
                .copied()
                .filter(|&id| {
                    self.place(child(&export.records, id, "block")) == (span.file, span.l0, span.c0)
                })
                .collect();

            // A macro's body is not among the bodies: its header holds it.
            let expands = self.tree.nodes[header]
                .fields
                .iter()
                .any(|(field, expect)| {
                    *field == "procedure_flags"
                        && matches!(expect, Expect::Int(v) if v & 0x4000 != 0)
                });

            if expands {
                let holder = export
                    .all_own(RecordTag::CodeProcedureBody)
                    .into_iter()
                    .find(|&id| {
                        let block = child(&export.records, id, "block");
                        self.place(block) == (span.file, span.l0, span.c0)
                    });

                if !found.is_empty() {
                    self.differ(body, "listed", "no typechecked body of a macro", "one");
                }

                match holder {
                    Some(id) => self.compare(body, child(&export.records, id, "block")),
                    None => self.differ(body, "unlisted", "a body on the macro's header", "none"),
                }

                continue;
            }

            let generic = self.tree.nodes[header].fields.iter().any(|(field, expect)| {
                *field == "arguments"
                    && matches!(expect, Expect::Nodes(a) if a.iter().any(|&n| self.tree.nodes[n].ty.as_deref() == Some("$T")))
            });
            // `$T`, `$N` or `$$n`.
            let polymorphic = self.tree.nodes[header]
                .fields
                .iter()
                .any(|(field, expect)| {
                    *field == "procedure_flags" && matches!(expect, Expect::Int(v) if v & 0x4 != 0)
                });

            if found.is_empty() {
                // A polymorph that is never called has no instance, and a module's procedure
                // that is never used need not be checked.
                if (polymorphic || span.file == 0) && !stdout.contains(&format!("E {uid} ")) {
                    self.skip(body);
                } else {
                    self.differ(body, "unlisted", "a typechecked body", "none");
                }
            }

            for id in found {
                if generic {
                    let instance = child(&export.records, id, "header");
                    let argument = refs(&export.records, instance, "arguments")
                        .get(1)
                        .copied()
                        .unwrap_or(0);
                    let ty = child(&export.records, argument, "type");
                    self.subst = (ty != 0).then(|| type_name(&export.records, ty));
                }

                let block = child(&export.records, id, "block");
                self.compare(body, block);
                self.subst = None;
            }
        }
    }

    /// Compare with what the program printed.
    fn run(&mut self, program: &Program, stdout: &str) {
        let mut ran: BTreeMap<i64, BTreeSet<String>> = BTreeMap::new();

        for line in stdout.lines() {
            let mut words = line.splitn(3, ' ');
            let (Some(what), Some(number), Some(rest)) = (words.next(), words.next(), words.next())
            else {
                continue;
            };

            if what == "E" {
                // `E <procedure> <site> <types>`, with `number` the procedure.
                let (site, types) = rest.split_once(' ').unwrap_or((rest, ""));
                let reached = format!("{number} {types}").trim_end().to_string();

                if let Ok(site) = site.parse() {
                    ran.entry(site).or_default().insert(reached);
                }
            } else if what == "T" {
                let Some(&(_, node)) = number
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| program.traces.get(n))
                else {
                    continue;
                };

                for got in self.types.get(&node).cloned().unwrap_or_default() {
                    let generic = self.tree.nodes[node].ty.as_deref() == Some("$T");

                    if got != rest && !generic {
                        self.differ(node, "type_of", rest, got);
                    }
                }
            }
        }

        for (site, reached) in ran {
            let exported = self.calls.get(&site).cloned().unwrap_or_default();

            if !reached.is_subset(&exported) {
                let program = self.program;
                self.out.add("Code_Procedure_Call.runs", || {
                    format!(
                        "the call numbered {site} runs {reached:?} (procedure and argument types), \
                         the export says {exported:?}\n{program}"
                    )
                });
            }
        }
    }

    /// `type_info` says what was written.
    fn infos(&mut self, program: &Program, stdout: &str) {
        for wanted in &program.infos {
            let name = wanted.split(' ').take(2).collect::<Vec<_>>().join(" ");
            let got = stdout
                .lines()
                .find(|l| l.split(' ').take(2).collect::<Vec<_>>().join(" ") == name)
                .unwrap_or("nothing");

            if got != wanted {
                let program = self.program;
                self.out.add("type_info.struct", || {
                    format!(
                        "type_info.struct: expected {wanted:?}, `type_info` says {got:?}\n{program}"
                    )
                });
            }
        }
    }

    /// Whether a node written at `span` may be reported from `start` to `end`.
    fn in_place(&self, node: Id, span: Span, start: (i64, i64), end: (i64, i64)) -> bool {
        let written = ((span.l0, span.c0), (span.l1, span.c1));

        if (start, end) == written {
            return true;
        }

        let source = &self.files[FILES[span.file]];
        let offset = |(line, column): (i64, i64)| {
            let before = usize::try_from(line - 1).ok()?;
            let line_start: usize = source
                .split_inclusive('\n')
                .take(before)
                .map(str::len)
                .sum();
            let at = line_start + usize::try_from(column - 1).ok()?;
            (at <= source.len()).then_some(at)
        };

        match self.tree.nodes[node].place {
            Place::Open => true,
            Place::Body => {
                let brace = self.tree.text(node).find('{').unwrap_or(0);
                let after = offset(written.1)
                    .zip(offset(end))
                    .and_then(|(from, to)| source.get(from..to));

                start.0 == span.l0
                    && start <= (span.l0, span.c0 + i64::try_from(brace).unwrap_or(0))
                    && after.is_some_and(|after| {
                        after
                            .split([' ', '\n', ';'])
                            .all(|word| word.is_empty() || word.starts_with('@'))
                    })
            }
            Place::Written => false,
        }
    }

    /// Count `node` and what it holds as reported.
    fn skip(&mut self, node: Id) {
        if !self.seen.insert(node) {
            return;
        }

        let tree = self.tree;

        for part in &tree.nodes[node].parts {
            if let Part::Node(child) = part {
                self.skip(*child);
            }
        }

        // A node the compiler makes is not written: what it holds is named by its fields only.
        for (_, expect) in &tree.nodes[node].fields {
            match expect {
                Expect::Node(child) => self.skip(*child),
                Expect::Nodes(children) => {
                    for &child in children {
                        self.skip(child);
                    }
                }
                _ => {}
            }
        }
    }

    /// Every node written is reported somewhere.
    fn unreported(&mut self) {
        for id in 0..self.tree.nodes.len() {
            let node = &self.tree.nodes[id];

            if node.span.is_none() || node.forgotten || self.seen.contains(&id) {
                continue;
            }

            // Text written again for `type_of` is not a node of its own.
            let kind = self.kind(id, "unreported");
            let at = self.describe(id);
            let program = self.program;
            self.out.add(kind.clone(), || {
                format!("{kind}: {at} is nowhere in the exported tree\n{program}")
            });
        }
    }
}

/// The text of the program, for a message.
pub fn listing(files: &Files) -> String {
    let mut out = String::new();

    for (name, text) in files {
        let _ = writeln!(out, "--- {name}");

        for (number, line) in text.lines().enumerate() {
            let _ = writeln!(out, "{:3}  {line}", number + 1);
        }
    }

    out
}

/// Compare the export of a generated program, and its run, with the tree the generator wrote.
pub fn compare(program: &Program, export: &Export, stdout: &str, listing: &str) -> Differences {
    let mut checker = Checker {
        export,
        files: &program.files,
        blocks: Vec::new(),
        holders: Vec::new(),
        tree: &program.tree,
        program: listing,
        out: Differences::default(),
        seen: BTreeSet::new(),
        subst: None,
        calls: BTreeMap::new(),
        types: BTreeMap::new(),
        bodies: BTreeMap::new(),
        traced: program.traces.iter().map(|&(_, node)| node).collect(),
    };

    checker.program(program, stdout);
    checker.run(program, stdout);
    checker.infos(program, stdout);
    checker.unreported();
    checker.out
}
