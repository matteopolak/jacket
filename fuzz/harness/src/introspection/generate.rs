//! Random programs that compile and run, written as the tree the compiler should report for them.
//!
//! Each procedure prints which it is, and the types of its arguments, when it runs; each call passes
//! a number of its own. So what a run prints says which procedure every call reached.

use super::export::Files;
use super::model::{Expect, Id, Part, Tree};

/// The program's files, in the order they are written: a file sees what the ones before it
/// declare. A file's index is its nodes' `Span::file`.
pub const FILES: [&str; 3] = ["modules/Lib/module.jai", "more.jai", "main.jai"];

/// Bytes read one at a time, zero past the end, so a shorter input is a smaller program.
struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bytes<'_> {
    fn below(&mut self, n: usize) -> usize {
        let byte = self.data.get(self.at).copied().unwrap_or(0);
        self.at += 1;
        usize::from(byte) % n.max(1)
    }

    fn flag(&mut self) -> bool {
        self.below(2) == 1
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Ty {
    Int,
    Float,
    Bool,
    Str,
    Struct(usize),
    /// A polymorphic procedure's `T`.
    Poly,
}

impl Ty {
    /// The type as the compiler names it.
    pub fn name(&self) -> String {
        match self {
            Ty::Int => "s64".into(),
            Ty::Float => "float32".into(),
            Ty::Bool => "bool".into(),
            Ty::Str => "string".into(),
            Ty::Struct(i) => format!("S{i}"),
            Ty::Poly => "$T".into(),
        }
    }

    /// The type as a program writes it.
    fn source(&self) -> String {
        match self {
            Ty::Int => "int".into(),
            Ty::Float => "float".into(),
            other => other.name(),
        }
    }
}

#[derive(Clone)]
struct Var {
    name: String,
    ty: Ty,
    decl: Id,
    assignable: bool,
}

#[derive(Clone)]
struct Param {
    name: String,
    ty: Ty,
    decl: Id,
    default: Option<Id>,
}

#[derive(Clone)]
struct Proc {
    name: String,
    decl: Id,
    /// The parameters after `site`.
    params: Vec<Param>,
    ret: Ty,
    overloaded: bool,
}

struct Struct {
    decl: Id,
    /// (name, type, declaration)
    members: Vec<(String, Ty, Id)>,
}

/// A generated program and what is known about it.
pub struct Program {
    pub tree: Tree,
    pub files: Files,
    /// The top-level declarations, compared with the ones the compiler lists.
    pub top: Vec<Id>,
    /// Each procedure: the number it prints, its header's node, and its body's.
    pub procs: Vec<(usize, Id, Id)>,
    /// `type_of` traces: the number printed, and the declaration it is about.
    pub traces: Vec<(usize, Id)>,
}

/// (declaration, name, members by name and declaration)
type Enum = (Id, String, Vec<(String, Id)>);

struct Gen<'a> {
    bytes: Bytes<'a>,
    tree: Tree,
    /// The parts of each of `FILES`, and which one is being written.
    parts: [Vec<Part>; 3],
    file: usize,
    /// Macros taking a `Code`, by declaration and name.
    macros: Vec<(Id, String)>,
    /// Constants inside a namespace: (namespace declaration, name, member declaration).
    spaced: Vec<(Id, String, Id, String, Id)>,
    enums: Vec<Enum>,
    /// Structs with an `operator +`.
    operators: Vec<usize>,
    top: Vec<Id>,
    procs: Vec<Proc>,
    bodies: Vec<(usize, Id, Id)>,
    structs: Vec<Struct>,
    constants: Vec<Var>,
    traces: Vec<(usize, Id)>,
    names: usize,
    sites: usize,
    depth: usize,
    in_poly: bool,
}

pub fn program(data: &[u8]) -> Program {
    let mut g = Gen {
        bytes: Bytes {
            data,
            at: 0,
        },
        tree: Tree::default(),
        parts: Default::default(),
        file: 0,
        macros: Vec::new(),
        spaced: Vec::new(),
        enums: Vec::new(),
        operators: Vec::new(),
        top: Vec::new(),
        procs: Vec::new(),
        bodies: Vec::new(),
        structs: Vec::new(),
        constants: Vec::new(),
        traces: Vec::new(),
        names: 0,
        sites: 0,
        depth: 0,
        in_poly: false,
    };

    g.program();

    let parts = std::mem::take(&mut g.parts);
    let files = FILES
        .iter()
        .zip(parts)
        .enumerate()
        .map(|(file, (name, parts))| (name.to_string(), g.tree.render(file, &parts)))
        .collect();

    Program {
        files,
        tree: g.tree,
        top: g.top,
        procs: g.bodies,
        traces: g.traces,
    }
}

impl Gen<'_> {
    fn program(&mut self) {
        self.write("#import \"Basic\";\n");
        self.declarations();
        self.file = 1;
        self.declarations();
        self.file = 2;
        self.write("#import \"Basic\";\n#import \"Lib\";\n#load \"more.jai\";\n");
        self.declarations();
        self.main();
    }

    fn write(&mut self, part: impl Into<Part>) {
        self.parts[self.file].push(part.into());
    }

    /// Some of each kind of top-level declaration, in the current file.
    fn declarations(&mut self) {
        for _ in 0..self.bytes.below(3) {
            self.constant();
        }

        for _ in 0..self.bytes.below(2) {
            self.enumeration();
        }

        for _ in 0..usize::from(self.file == 2) + self.bytes.below(2) {
            self.structure();
        }

        if self.bytes.below(3) == 2 {
            self.operator_overload();
        }

        if self.bytes.below(3) == 2 {
            self.namespace();
        }

        if self.bytes.below(3) == 2 {
            self.macro_with_code();
        }

        for _ in 0..self.bytes.below(3) {
            let overloaded = self.bytes.below(4) == 3;
            self.procedure(false, overloaded);
        }

        for _ in 0..self.bytes.below(2) {
            self.procedure(true, false);
        }
    }

    fn name(&mut self, prefix: &str) -> String {
        self.names += 1;
        format!("{prefix}{}", self.names)
    }

    fn top_level(&mut self, decl: Id) {
        self.top.push(decl);
        self.write(decl);
        self.write("\n");
    }

    /// `@text`, after a declaration.
    fn note(&mut self) -> Id {
        let text = self.name("note");
        let node = self.tree.add("Code_Note", vec![format!("@{text}").into()]);
        self.tree.field(node, "text", Expect::Str(text));
        node
    }

    /// Maybe a note on `holder`, which is written after it.
    fn notes(&mut self, holder: Id) -> Option<Id> {
        if self.bytes.below(4) != 3 {
            return None;
        }

        let note = self.note();
        self.tree.field(holder, "notes", Expect::Nodes(vec![note]));
        Some(note)
    }

    fn scalar(&mut self) -> Ty {
        match self.bytes.below(4) {
            0 => Ty::Int,
            1 => Ty::Float,
            2 => Ty::Bool,
            _ => Ty::Str,
        }
    }

    fn literal(&mut self, ty: &Ty) -> Id {
        let (text, value_type, field, value, flags) = match ty {
            Ty::Int => {
                let v = self.bytes.below(100) as i64;
                (v.to_string(), 1, "_s64", Expect::Int(v), 1)
            }
            Ty::Float => {
                let v = self.bytes.below(40) as f64 + 0.5;
                let bits = Expect::Int(v.to_bits() as i64);
                (format!("{v:?}"), 1, "_float64", bits, 5)
            }
            Ty::Bool => {
                let v = self.bytes.flag();
                (v.to_string(), 3, "_s64", Expect::Int(v.into()), 0)
            }
            Ty::Str => {
                let v = ["", "a", "bc", "d e"][self.bytes.below(4)];
                (format!("\"{v}\""), 2, "_string", Expect::Str(v.into()), 0)
            }
            Ty::Struct(i) => return self.struct_literal(*i),
            Ty::Poly => unreachable!("a literal has a concrete type"),
        };

        let node = self.tree.add("Code_Literal", vec![text.into()]);
        self.tree.field(node, "value_type", Expect::Int(value_type));
        self.tree.field(node, field, value);
        self.tree.field(node, "value_flags", Expect::Int(flags));
        self.tree.typed(node, ty.name())
    }

    /// An integer literal below `limit`.
    fn small(&mut self, limit: usize) -> Id {
        let v = self.bytes.below(limit) as i64;
        let node = self.tree.add("Code_Literal", vec![v.to_string().into()]);
        self.tree.field(node, "value_type", Expect::Int(1));
        self.tree.field(node, "_s64", Expect::Int(v));
        self.tree.field(node, "value_flags", Expect::Int(1));
        self.tree.typed(node, "s64")
    }

    /// A use of a name.
    fn ident(&mut self, name: &str, decl: Option<Id>, ty: Option<String>) -> Id {
        let node = self.tree.add("Code_Ident", vec![name.into()]);
        self.tree.field(node, "name", Expect::Str(name.into()));
        self.tree.nodes[node].ty = ty;

        match decl {
            Some(decl) => self
                .tree
                .field(node, "resolved_declaration", Expect::Decl(decl)),
            None => self.tree.field(node, "resolved_declaration", Expect::Skip),
        }
    }

    /// The name of a type, as `Code_Type_Instantiation`.
    fn type_inst(&mut self, ty: &Ty) -> Id {
        let written = match ty {
            Ty::Poly => "T".to_string(),
            other => other.source(),
        };
        let decl = match ty {
            Ty::Struct(i) => Some(self.structs[*i].decl),
            _ => None,
        };
        let ident = self.ident(&written, decl, None);
        let node = self.tree.add("Code_Type_Instantiation", vec![ident.into()]);
        self.tree
            .field(node, "type_valued_expression", Expect::Node(ident));
        self.tree.field(node, "result", Expect::Skip);
        node
    }

    /// `name: type = value`, with either of the last two left out.
    fn declaration(
        &mut self,
        name: &str,
        ty: &Ty,
        written: bool,
        value: Option<Id>,
        constant: bool,
    ) -> Id {
        let type_inst = written.then(|| self.type_inst(ty));
        let mut parts: Vec<Part> = vec![name.into()];

        match (type_inst, value) {
            (Some(t), Some(v)) => parts.extend([": ".into(), t.into(), " = ".into(), v.into()]),
            (Some(t), None) => parts.extend([": ".into(), t.into()]),
            (None, Some(v)) => {
                let op = if constant {
                    " :: "
                } else {
                    " := "
                };
                parts.extend([op.into(), v.into()]);
            }
            (None, None) => unreachable!("a declaration has a type or a value"),
        }

        let node = self.tree.add("Code_Declaration", parts);
        self.tree.nodes[node].name = name.into();
        self.tree.field(node, "name", Expect::Str(name.into()));

        if let Some(t) = type_inst {
            self.tree.field(node, "type_inst", Expect::Node(t));
        }

        if let Some(v) = value {
            self.tree.field(node, "expression", Expect::Node(v));
        }

        if *ty != Ty::Poly || value.is_some() || written {
            self.tree.typed(node, ty.name());
        }

        node
    }

    fn constant(&mut self) {
        let name = self.name("K");
        let ty = self.scalar();
        let value = self.literal(&ty);
        let node = self.declaration(&name, &ty, false, Some(value), true);
        self.tree.field(node, "flags", Expect::Int(0x100001));

        // A float constant stays untyped: it is `float64` until a use gives it a type.
        if ty == Ty::Float {
            self.tree.typed(node, "float64");
            self.tree.typed(value, "float64");
        }
        self.constants.push(Var {
            name,
            ty,
            decl: node,
            assignable: false,
        });
        self.top.push(node);
        self.write(node);
        self.write(";\n");
    }

    fn structure(&mut self) {
        let index = self.structs.len();
        let base = (!self.structs.is_empty() && self.bytes.below(3) == 2)
            .then(|| self.bytes.below(self.structs.len()));
        let name = format!("S{index}");
        let mut members = Vec::new();
        let mut decls = Vec::new();
        let mut inner: Vec<Part> = vec!["struct {\n".into()];

        if let Some(base) = base {
            let ty = Ty::Struct(base);
            let node = self.declaration("base", &ty, true, None, false);
            self.tree.field(node, "flags", Expect::Int(0));
            decls.push(node);
            inner.extend(["    using ".into(), node.into(), ";\n".into()]);
        }

        for i in 0..1 + self.bytes.below(3) {
            let member = format!("m{index}_{i}");
            let ty = self.scalar();
            let value = self.bytes.flag().then(|| self.literal(&ty));
            let node = self.declaration(&member, &ty, true, value, false);
            self.tree.field(node, "flags", Expect::Int(0));
            let note = self.notes(node);
            members.push((member, ty, node));
            decls.push(node);
            inner.extend(["    ".into(), node.into(), ";".into()]);

            if let Some(note) = note {
                inner.extend([" ".into(), note.into()]);
            }

            inner.push("\n".into());
        }

        inner.push("}".into());

        let block = self.tree.add("Code_Block", inner);
        self.tree.field(block, "block_type", Expect::Int(2));
        let listed = match base {
            // The block also lists what `using` brings in.
            Some(_) => Expect::Skip,
            None => Expect::Nodes(decls.clone()),
        };
        self.tree.field(block, "members", listed);
        self.tree.field(block, "statements", Expect::Nodes(decls));
        self.tree.field(block, "belongs_to_struct", Expect::Skip);

        // The struct and its block are one stretch of source.
        let node = self.tree.add("Code_Struct", vec![block.into()]);
        self.tree.field(node, "block", Expect::Node(block));
        self.tree.field(node, "defined_type", Expect::Skip);

        let note = self.notes(node);
        let decl = self.named(&name, node);

        if note.is_some() {
            self.tree.field(decl, "notes", Expect::Skip);
        }

        if let Some(base) = base {
            members.extend(self.structs[base].members.clone());
        }

        self.structs.push(Struct {
            decl,
            members,
        });
        self.top.push(decl);
        self.write(decl);

        if let Some(note) = note {
            self.write(" ");
            self.write(note);
        }

        self.write("\n");
    }

    /// `name :: value`, at the top level.
    fn named(&mut self, name: &str, value: Id) -> Id {
        let decl = self.tree.add(
            "Code_Declaration",
            vec![format!("{name} :: ").into(), value.into()],
        );
        self.tree.nodes[decl].name = name.into();
        self.tree.field(decl, "name", Expect::Str(name.into()));
        self.tree.field(decl, "expression", Expect::Node(value));
        self.tree.field(decl, "flags", Expect::Int(0x100001));
        decl
    }

    fn enumeration(&mut self) {
        let name = self.name("E");
        let backing = self.ident("u8", None, None);
        let type_inst = self
            .tree
            .add("Code_Type_Instantiation", vec![backing.into()]);
        self.tree
            .field(type_inst, "type_valued_expression", Expect::Node(backing));
        self.tree.field(type_inst, "result", Expect::Skip);

        let mut inner: Vec<Part> = vec!["{\n".into()];
        let mut decls = Vec::new();
        let mut members = Vec::new();

        for i in 0..1 + self.bytes.below(3) {
            let member = format!("{name}_{i}");
            let value = (self.bytes.below(3) == 2).then(|| {
                let v = 10 * (i as i64 + 1);
                let node = self.tree.add("Code_Literal", vec![v.to_string().into()]);
                self.tree.field(node, "value_type", Expect::Int(1));
                self.tree.field(node, "_s64", Expect::Int(v));
                self.tree.field(node, "value_flags", Expect::Int(1));
                node
            });
            let mut parts: Vec<Part> = vec![member.clone().into()];

            if let Some(value) = value {
                parts.extend([" :: ".into(), value.into()]);
            }

            let node = self.tree.add("Code_Declaration", parts);
            self.tree.nodes[node].name = member.clone();
            self.tree.field(node, "name", Expect::Str(member.clone()));
            self.tree.field(node, "flags", Expect::Int(1));

            if let Some(value) = value {
                self.tree.field(node, "expression", Expect::Node(value));
            }

            inner.extend(["    ".into(), node.into(), ";\n".into()]);
            decls.push(node);
            members.push((member, node));
        }

        inner.push("}".into());

        let block = self.tree.add("Code_Block", inner);
        self.tree.field(block, "block_type", Expect::Int(2));
        self.tree
            .field(block, "members", Expect::Nodes(decls.clone()));
        self.tree.field(block, "statements", Expect::Nodes(decls));

        let node = self.tree.add(
            "Code_Enum",
            vec!["enum ".into(), type_inst.into(), " ".into(), block.into()],
        );
        self.tree.field(node, "block", Expect::Node(block));
        self.tree
            .field(node, "internal_type_inst", Expect::Node(type_inst));
        self.tree.field(node, "external_type", Expect::Skip);

        let note = self.notes(node);
        let decl = self.named(&name, node);

        if note.is_some() {
            self.tree.field(decl, "notes", Expect::Skip);
        }

        self.enums.push((decl, name, members));
        self.top.push(decl);
        self.write(decl);

        if let Some(note) = note {
            self.write(" ");
            self.write(note);
        }

        self.write("\n");
    }

    /// `operator + :: (a: S, b: S) -> S`, for a struct of the current file that has none.
    fn operator_overload(&mut self) {
        let Some(index) = (0..self.structs.len()).find(|i| !self.operators.contains(i)) else {
            return;
        };
        let ty = Ty::Struct(index);
        let a = self.declaration("a", &ty, true, None, false);
        let b = self.declaration("b", &ty, true, None, false);
        let ret_inst = self.type_inst(&ty);
        let ret = self.tree.add("Code_Declaration", vec![ret_inst.into()]);
        self.tree.field(ret, "name", Expect::Str(String::new()));
        self.tree.field(ret, "type_inst", Expect::Node(ret_inst));
        self.tree.typed(ret, ty.name());

        let value = self.ident("a", Some(a), Some(ty.name()));
        let statement = self
            .tree
            .add("Code_Return", vec!["return ".into(), value.into()]);
        let argument = self.argument(value, None);
        self.tree.nodes[argument].fields[0].1 = Expect::Node(value);
        self.tree.field(
            statement,
            "arguments_unsorted",
            Expect::Nodes(vec![argument]),
        );
        let body = self.tree.add(
            "Code_Block",
            vec!["{ ".into(), statement.into(), "; }".into()],
        );
        self.tree.field(body, "block_type", Expect::Int(1));
        self.tree
            .field(body, "statements", Expect::Nodes(vec![statement]));

        let header = self.tree.add(
            "Code_Procedure_Header",
            vec![
                "operator + :: (".into(),
                a.into(),
                ", ".into(),
                b.into(),
                ") -> ".into(),
                ret.into(),
                " ".into(),
                body.into(),
            ],
        );
        self.tree.field(header, "name", Expect::Skip);
        self.tree
            .field(header, "arguments", Expect::Nodes(vec![a, b]));
        self.tree.field(header, "returns", Expect::Nodes(vec![ret]));
        self.tree.field(header, "body_or_null", Expect::Skip);

        let decl = self.tree.add("Code_Declaration", vec![header.into()]);
        self.tree.nodes[decl].name = "operator+".into();
        self.tree
            .field(decl, "name", Expect::Str("operator+".into()));
        self.tree.field(decl, "expression", Expect::Node(header));
        self.tree.field(decl, "flags", Expect::Int(0x100001));

        self.bodies.push((self.bodies.len(), header, body));
        self.operators.push(index);
        self.top_level(decl);
    }

    /// `N :: struct { K :: value; }`, read elsewhere as `N.K`.
    fn namespace(&mut self) {
        let name = self.name("N");
        let constant = self.name("C");
        let value = self.literal(&Ty::Int);
        let member = self.declaration(&constant, &Ty::Int, false, Some(value), true);
        self.tree.field(member, "flags", Expect::Int(1));
        let block = self.tree.add(
            "Code_Block",
            vec!["struct { ".into(), member.into(), "; }".into()],
        );
        self.tree.field(block, "block_type", Expect::Int(2));
        self.tree
            .field(block, "members", Expect::Nodes(vec![member]));
        self.tree
            .field(block, "statements", Expect::Nodes(vec![member]));
        self.tree.field(block, "belongs_to_struct", Expect::Skip);

        let node = self.tree.add("Code_Struct", vec![block.into()]);
        self.tree.field(node, "block", Expect::Node(block));
        self.tree.field(node, "defined_type", Expect::Skip);
        let decl = self.named(&name, node);
        self.spaced.push((decl, name, value, constant, member));
        self.top_level(decl);
    }

    /// `m :: (c: Code) #expand { #insert c; }`.
    fn macro_with_code(&mut self) {
        let name = self.name("mac");
        let code = self.ident("Code", None, None);
        let type_inst = self.tree.add("Code_Type_Instantiation", vec![code.into()]);
        self.tree
            .field(type_inst, "type_valued_expression", Expect::Node(code));
        self.tree.field(type_inst, "result", Expect::Skip);
        let param = self
            .tree
            .add("Code_Declaration", vec!["c: ".into(), type_inst.into()]);
        self.tree.nodes[param].name = "c".into();
        self.tree.field(param, "name", Expect::Str("c".into()));
        self.tree.field(param, "type_inst", Expect::Node(type_inst));

        let used = self.ident("c", Some(param), None);
        let insert = self.tree.add(
            "Code_Directive_Insert",
            vec!["#insert ".into(), used.into()],
        );
        self.tree.field(insert, "expression", Expect::Node(used));
        let body = self
            .tree
            .add("Code_Block", vec!["{ ".into(), insert.into(), "; }".into()]);
        self.tree.field(body, "block_type", Expect::Int(1));
        self.tree
            .field(body, "statements", Expect::Nodes(vec![insert]));

        let header = self.tree.add(
            "Code_Procedure_Header",
            vec![
                format!("{name} :: (").into(),
                param.into(),
                ") #expand ".into(),
                body.into(),
            ],
        );
        self.tree.field(header, "name", Expect::Str(name.clone()));
        self.tree
            .field(header, "arguments", Expect::Nodes(vec![param]));
        self.tree.field(header, "body_or_null", Expect::Skip);
        // A macro.
        self.tree
            .field(header, "procedure_flags", Expect::Int(0x4000));

        let decl = self.tree.add("Code_Declaration", vec![header.into()]);
        self.tree.nodes[decl].name = name.clone();
        self.tree.field(decl, "name", Expect::Str(name.clone()));
        self.tree.field(decl, "expression", Expect::Node(header));
        self.tree.field(decl, "flags", Expect::Int(0x100001));

        self.bodies.push((self.bodies.len(), header, body));
        self.macros.push((decl, name));
        self.top_level(decl);
    }

    fn struct_literal(&mut self, index: usize) -> Id {
        let ty = Ty::Struct(index);
        let type_inst = self.type_inst(&ty);
        let mut parts: Vec<Part> = vec![type_inst.into(), ".{".into()];
        let mut arguments = Vec::new();
        let members = self.structs[index].members.clone();

        for (name, member_ty, _) in &members {
            if !self.bytes.flag() {
                continue;
            }

            if !arguments.is_empty() {
                parts.push(", ".into());
            }

            let left = self.ident(name, None, None);
            let right = self.literal(member_ty);
            let node = self.binary_node(left, " = ", 61, right, None);
            arguments.push(node);
            parts.push(node.into());
        }

        parts.push("}".into());

        let info = self.tree.add("Code_Struct_Literal_Info", Vec::new());
        self.tree
            .field(info, "type_expression", Expect::Node(type_inst));
        self.tree.field(info, "arguments", Expect::Nodes(arguments));

        let node = self.tree.add("Code_Literal", parts);
        self.tree.field(node, "value_type", Expect::Int(7));
        self.tree
            .field(node, "struct_literal_info", Expect::Node(info));
        self.tree.typed(node, ty.name())
    }

    fn binary_node(&mut self, left: Id, op: &str, code: i64, right: Id, ty: Option<&Ty>) -> Id {
        let node = self.tree.add(
            "Code_Binary_Operator",
            vec![left.into(), op.into(), right.into()],
        );
        self.tree.field(node, "operator_type", Expect::Int(code));
        self.tree.field(node, "left", Expect::Node(left));
        self.tree.field(node, "right", Expect::Node(right));
        self.tree.nodes[node].ty = ty.map(Ty::name);
        node
    }

    /// An expression of type `ty` that can be written as an operand.
    fn expr(&mut self, ty: &Ty, vars: &[Var]) -> Expr {
        self.depth += 1;
        let out = self.expr_inner(ty, vars);
        self.depth -= 1;
        out
    }

    fn expr_inner(&mut self, ty: &Ty, vars: &[Var]) -> Expr {
        let choice = if self.depth > 3 {
            self.bytes.below(2)
        } else {
            self.bytes.below(8)
        };

        match choice {
            1 => {
                if let Some(var) = self.pick(ty, vars) {
                    return Expr::atom(self.ident(&var.name, Some(var.decl), Some(ty.name())));
                }
            }
            2 => {
                if let Some(call) = self.call(ty, vars) {
                    return Expr::atom(call);
                }
            }
            3 => {
                if let Some(node) = self.member(ty, vars) {
                    return Expr::atom(node);
                }
            }
            4 => {
                if let Some(node) = self.operator(ty, vars) {
                    return node;
                }
            }
            5 => return self.parenthesized(ty, vars),
            6 => {
                if let Some(node) = self.unary(ty, vars) {
                    return Expr {
                        node,
                        compound: true,
                    };
                }
            }
            7 => {
                if let Some(node) = self.conversion(ty, vars) {
                    return node;
                }
            }
            _ => {}
        }

        match ty {
            // `T` has no literal: a parameter of that type is always in scope.
            Ty::Poly => {
                let var = self.pick(ty, vars).expect("a `T` in a polymorph's scope");
                Expr::atom(self.ident(&var.name, Some(var.decl), Some(ty.name())))
            }
            _ => Expr::atom(self.literal(ty)),
        }
    }

    fn pick(&mut self, ty: &Ty, vars: &[Var]) -> Option<Var> {
        let fitting: Vec<&Var> = self
            .constants
            .iter()
            .chain(vars)
            .filter(|v| v.ty == *ty)
            .collect();

        (!fitting.is_empty()).then(|| fitting[self.bytes.below(fitting.len())].clone())
    }

    /// Write `expr` where an operand is needed, in parentheses when it is an operation.
    fn operand(&mut self, expr: &Expr) -> Vec<Part> {
        if !expr.compound {
            return vec![expr.node.into()];
        }

        self.tree.nodes[expr.node].flags |= 0x10;
        vec!["(".into(), expr.node.into(), ")".into()]
    }

    fn parenthesized(&mut self, ty: &Ty, vars: &[Var]) -> Expr {
        let mut inner = self.expr(ty, vars);

        if inner.compound {
            // Its user adds the parentheses.
            return inner;
        }

        // A name or a literal in parentheses of its own is one node, not two.
        if self.tree.nodes[inner.node].flags & 0x10 == 0 {
            inner.compound = true;
        }

        inner
    }

    fn operator(&mut self, ty: &Ty, vars: &[Var]) -> Option<Expr> {
        let (operand, op, code) = match ty {
            Ty::Int => {
                let (op, code) = [
                    (" + ", 43),
                    (" - ", 45),
                    (" * ", 42),
                    (" & ", 38),
                    (" | ", 124),
                ][self.bytes.below(5)];
                (Ty::Int, op, code)
            }
            Ty::Float => {
                let (op, code) = [(" + ", 43), (" - ", 45), (" * ", 42)][self.bytes.below(3)];
                (Ty::Float, op, code)
            }
            Ty::Bool => match self.bytes.below(3) {
                0 => (Ty::Bool, " && ", 133),
                1 => (Ty::Bool, " || ", 134),
                _ => {
                    let (op, code) = [
                        (" == ", 131),
                        (" != ", 132),
                        (" < ", 60),
                        (" > ", 62),
                        (" <= ", 135),
                        (" >= ", 136),
                    ][self.bytes.below(6)];
                    (Ty::Int, op, code)
                }
            },
            _ => return None,
        };

        // Arithmetic on float constants stays untyped, so one operand is a variable.
        let left = if operand == Ty::Float {
            let found: Vec<Var> = vars.iter().filter(|v| v.ty == operand).cloned().collect();

            if found.is_empty() {
                return None;
            }

            let var = found[self.bytes.below(found.len())].clone();
            Expr::atom(self.ident(&var.name, Some(var.decl), Some(operand.name())))
        } else {
            self.expr(&operand, vars)
        };
        let right = self.expr(&operand, vars);
        let mut parts = self.operand(&left);
        parts.push(op.into());
        parts.extend(self.operand(&right));

        let node = self.tree.add("Code_Binary_Operator", parts);
        self.tree.field(node, "operator_type", Expect::Int(code));
        self.tree.field(node, "left", Expect::Node(left.node));
        self.tree.field(node, "right", Expect::Node(right.node));
        self.tree.typed(node, ty.name());
        Some(Expr {
            node,
            compound: true,
        })
    }

    fn unary(&mut self, ty: &Ty, vars: &[Var]) -> Option<Id> {
        let (op, code) = match ty {
            Ty::Int => [("-", 45), ("~", 126)][self.bytes.below(2)],
            Ty::Bool => ("!", 33),
            _ => return None,
        };
        // A negated literal is one literal, so the operand is a name.
        let var = self.pick(ty, vars)?;
        let sub = self.ident(&var.name, Some(var.decl), Some(ty.name()));
        let node = self
            .tree
            .add("Code_Unary_Operator", vec![op.into(), sub.into()]);
        self.tree.field(node, "operator_type", Expect::Int(code));
        self.tree.field(node, "subexpression", Expect::Node(sub));
        Some(self.tree.typed(node, ty.name()))
    }

    /// `cast(T) x`, `x.(T)` or `ifx`.
    fn conversion(&mut self, ty: &Ty, vars: &[Var]) -> Option<Expr> {
        if !matches!(ty, Ty::Int | Ty::Float) {
            return None;
        }

        let var = self.pick(&Ty::Int, vars)?;
        let from = self.ident(&var.name, Some(var.decl), Some("s64".into()));
        let target = self.type_inst(ty);
        let postfix = self.bytes.flag();
        let parts = if postfix {
            vec![from.into(), ".(".into(), target.into(), ")".into()]
        } else {
            vec!["cast(".into(), target.into(), ") ".into(), from.into()]
        };
        let node = self.tree.add("Code_Cast", parts);
        self.tree.field(node, "target_type", Expect::Node(target));
        self.tree.field(node, "expression", Expect::Node(from));
        let flags = if postfix {
            0x1000
        } else {
            0
        };
        self.tree.field(node, "cast_flags", Expect::Int(flags));
        self.tree.typed(node, ty.name());
        // `cast(T) a + b` converts the sum, so as an operand it takes parentheses.
        Some(Expr {
            node,
            compound: !postfix,
        })
    }

    /// `x.member` of a struct variable.
    fn member(&mut self, ty: &Ty, vars: &[Var]) -> Option<Id> {
        let mut found = Vec::new();

        for var in vars {
            if let Ty::Struct(i) = var.ty {
                for (name, member_ty, decl) in &self.structs[i].members {
                    if member_ty == ty {
                        found.push((var.clone(), name.clone(), *decl));
                    }
                }
            }
        }

        if found.is_empty() {
            return None;
        }

        let (var, name, decl) = found[self.bytes.below(found.len())].clone();
        let left = self.ident(&var.name, Some(var.decl), Some(var.ty.name()));
        let right = self.ident(&name, Some(decl), Some(ty.name()));
        Some(self.binary_node(left, ".", 46, right, Some(ty)))
    }

    /// A call returning `ty`, to a procedure declared so far.
    fn call(&mut self, ty: &Ty, vars: &[Var]) -> Option<Id> {
        let polys = self
            .procs
            .iter()
            .enumerate()
            .filter(|(_, p)| p.ret == Ty::Poly);
        let fitting: Vec<usize> = self
            .procs
            .iter()
            .enumerate()
            .filter(|(_, p)| p.ret == *ty)
            .map(|(i, _)| i)
            .chain(polys.filter(|_| *ty != Ty::Poly).map(|(i, _)| i))
            .collect();

        if fitting.is_empty() {
            return None;
        }

        let proc = self.procs[fitting[self.bytes.below(fitting.len())]].clone();
        Some(self.call_to(&proc, ty, vars))
    }

    fn call_to(&mut self, proc: &Proc, ty: &Ty, vars: &[Var]) -> Id {
        self.sites += 1;
        let site = self.sites;

        let callee_ty = None;
        // An overloaded name has no declaration to point at: the run says which one was reached.
        let declared = (!proc.overloaded).then_some(proc.decl);
        let callee = self.ident(&proc.name, declared, callee_ty);

        let number = self.tree.add("Code_Literal", vec![site.to_string().into()]);
        self.tree.field(number, "value_type", Expect::Int(1));
        self.tree.field(number, "_s64", Expect::Int(site as i64));
        self.tree.field(number, "value_flags", Expect::Int(1));
        self.tree.typed(number, "s64");

        let mut parts: Vec<Part> = vec![callee.into(), "(".into(), number.into()];
        let mut unsorted = vec![self.argument(number, None)];
        let mut sorted = vec![number];

        // Which parameters are written, and in what order.
        let named = !proc.params.is_empty() && self.bytes.below(3) == 2;
        let mut order: Vec<usize> = (0..proc.params.len()).collect();

        if named && order.len() > 1 && self.bytes.flag() {
            order.reverse();
        }

        let mut values = vec![None; proc.params.len()];
        let mut skipped = false;

        for i in order {
            let param = &proc.params[i];

            // Without names, only the last parameters can be left to their defaults.
            if param.default.is_some()
                && (named || skipped || i + 1 == proc.params.len())
                && self.bytes.flag()
            {
                skipped = true;
                continue;
            }

            if skipped && !named {
                skipped = false;
            }

            let wanted = if param.ty == Ty::Poly {
                ty.clone()
            } else {
                param.ty.clone()
            };
            let value = self.expr(&wanted, vars);
            parts.push(", ".into());
            let label = named.then(|| self.ident(&param.name, None, None));

            if let Some(label) = label {
                parts.extend([label.into(), " = ".into()]);
            }

            let written = self.operand(&value);
            parts.extend(written);
            unsorted.push(self.argument(value.node, label));
            values[i] = Some(value.node);
        }

        for (value, param) in values.iter().zip(&proc.params) {
            sorted.extend(value.or(param.default));
        }

        parts.push(")".into());

        let node = self.tree.add("Code_Procedure_Call", parts);
        self.tree
            .field(node, "procedure_expression", Expect::Node(callee));
        self.tree
            .field(node, "arguments_unsorted", Expect::Nodes(unsorted));
        self.tree
            .field(node, "arguments_sorted", Expect::Nodes(sorted));
        self.tree.field(
            node,
            "resolved_procedure_expression",
            Expect::Tag("Code_Procedure_Header"),
        );

        if proc.overloaded {
            self.tree.field(node, "overloads", Expect::Skip);
        }

        self.tree.typed(node, ty.name())
    }

    fn argument(&mut self, expression: Id, name: Option<Id>) -> Id {
        let node = self.tree.add("Code_Argument", Vec::new());
        self.tree
            .field(node, "expression", Expect::Same(expression));

        if let Some(name) = name {
            self.tree.field(node, "name", Expect::Node(name));
        }

        node
    }

    /// `name :: (site: int, ...) -> ret { ... }`.
    fn procedure(&mut self, poly: bool, overloaded: bool) {
        let uid = self.bodies.len();
        // A pair of overloads shares a name and differs in the first parameter's type.
        let (name, first) = match self.procs.iter().rev().find(|p| p.overloaded) {
            Some(other)
                if overloaded
                    && other.params.len() == 1
                    && self.procs.iter().filter(|p| p.name == other.name).count() == 1 =>
            {
                let first = if other.params[0].ty == Ty::Int {
                    Ty::Str
                } else {
                    Ty::Int
                };
                (other.name.clone(), Some(first))
            }
            _ => (
                self.name(if poly {
                    "g"
                } else {
                    "f"
                }),
                None,
            ),
        };

        let ret = if poly {
            Ty::Poly
        } else if overloaded {
            Ty::Int
        } else {
            self.scalar()
        };

        let site_decl = self.declaration("site", &Ty::Int, true, None, false);
        let mut params = Vec::new();

        if poly {
            let generic = self.ident("T", None, None);
            self.tree.nodes[generic].parts = vec!["$T".into()];
            self.tree.field(generic, "flags", Expect::Int(1));
            let type_inst = self
                .tree
                .add("Code_Type_Instantiation", vec![generic.into()]);
            self.tree
                .field(type_inst, "type_valued_expression", Expect::Node(generic));
            self.tree.field(type_inst, "result", Expect::Skip);
            let decl = self
                .tree
                .add("Code_Declaration", vec!["x: ".into(), type_inst.into()]);
            self.tree.nodes[decl].name = "x".into();
            self.tree.field(decl, "name", Expect::Str("x".into()));
            self.tree.field(decl, "type_inst", Expect::Node(type_inst));
            self.tree.typed(decl, "$T");
            params.push(Param {
                name: "x".into(),
                ty: Ty::Poly,
                decl,
                default: None,
            });
        } else {
            let count = if overloaded {
                1
            } else {
                self.bytes.below(3)
            };

            for i in 0..count {
                let param = format!("p{i}");
                let ty = match &first {
                    Some(ty) => ty.clone(),
                    None if overloaded => Ty::Int,
                    None if !self.structs.is_empty() && self.bytes.below(5) == 4 => {
                        Ty::Struct(self.bytes.below(self.structs.len()))
                    }
                    None => self.scalar(),
                };
                let default = (!overloaded && !matches!(ty, Ty::Struct(_)) && self.bytes.flag())
                    .then(|| self.literal(&ty));
                // `p := value` takes its type from the value.
                let written = default.is_none() || self.bytes.flag();
                let decl = self.declaration(&param, &ty, written, default, false);
                params.push(Param {
                    name: param,
                    ty,
                    decl,
                    default,
                });
            }
        }

        let mut parts: Vec<Part> = vec![format!("{name} :: (").into(), site_decl.into()];
        let mut arguments = vec![site_decl];

        for param in &params {
            parts.extend([", ".into(), param.decl.into()]);
            arguments.push(param.decl);
        }

        let ret_inst = self.type_inst(&ret);
        let ret_decl = self.tree.add("Code_Declaration", vec![ret_inst.into()]);
        self.tree
            .field(ret_decl, "name", Expect::Str(String::new()));
        self.tree
            .field(ret_decl, "type_inst", Expect::Node(ret_inst));
        self.tree.typed(ret_decl, ret.name());
        parts.extend([") -> ".into(), ret_decl.into(), " ".into()]);

        let mut vars: Vec<Var> = params
            .iter()
            .map(|p| Var {
                name: p.name.clone(),
                ty: p.ty.clone(),
                decl: p.decl,
                assignable: false,
            })
            .collect();
        vars.push(Var {
            name: "site".into(),
            ty: Ty::Int,
            decl: site_decl,
            assignable: false,
        });

        // The trace: which procedure this is, who called it and with what.
        let mut format = format!("print(\"E {uid} %");
        let mut values = String::from("site");

        for param in &params {
            format.push_str(" %");
            values.push_str(&format!(", type_of({})", param.name));
        }

        let trace = self.tree.add(
            "Code_Procedure_Call",
            vec![format!("{format}\\n\", {values})").into()],
        );
        self.tree.nodes[trace].opaque = true;

        self.in_poly = poly;
        let body = self.block(&mut vars, Some(trace), Some(&ret), 1);
        self.in_poly = false;
        parts.push(body.into());

        let header = self.tree.add("Code_Procedure_Header", parts);
        self.tree.field(header, "name", Expect::Str(name.clone()));
        self.tree
            .field(header, "arguments", Expect::Nodes(arguments));
        self.tree
            .field(header, "returns", Expect::Nodes(vec![ret_decl]));
        self.tree.field(header, "body_or_null", Expect::Skip);
        self.tree
            .field(header, "polymorph_source_header", Expect::Skip);

        if poly {
            // Polymorphic.
            self.tree.field(header, "procedure_flags", Expect::Int(0x4));
        }

        let decl = self.tree.add("Code_Declaration", vec![header.into()]);
        self.tree.nodes[decl].name = name.clone();
        self.tree.field(decl, "name", Expect::Str(name.clone()));
        self.tree.field(decl, "expression", Expect::Node(header));
        self.tree.field(decl, "flags", Expect::Int(0x100001));

        self.bodies.push((uid, header, body));
        self.procs.push(Proc {
            name,
            decl,
            params,
            ret,
            overloaded,
        });
        self.top_level(decl);
    }

    fn main(&mut self) {
        let mut vars = Vec::new();
        let body = self.block(&mut vars, None, None, 1);
        let header = self.tree.add(
            "Code_Procedure_Header",
            vec!["main :: () ".into(), body.into()],
        );
        self.tree.field(header, "name", Expect::Str("main".into()));
        self.tree.field(header, "body_or_null", Expect::Skip);

        let decl = self.tree.add("Code_Declaration", vec![header.into()]);
        self.tree.nodes[decl].name = "main".into();
        self.tree.field(decl, "name", Expect::Str("main".into()));
        self.tree.field(decl, "expression", Expect::Node(header));
        self.tree.field(decl, "flags", Expect::Int(0x100001));
        self.bodies.push((self.bodies.len(), header, body));
        self.top_level(decl);
    }

    /// Whether `node` reads a variable or calls something.
    fn runs(&self, node: Id) -> bool {
        let found = &self.tree.nodes[node];
        found.tag == "Code_Procedure_Call"
            || found.tag == "Code_Ident" && !self.tree.text(node).starts_with('K')
            || found
                .parts
                .iter()
                .any(|part| matches!(part, Part::Node(child) if self.runs(*child)))
    }

    fn block_if(&mut self, dead: bool, vars: &mut Vec<Var>, indent: usize) -> Id {
        self.tree.dead += usize::from(dead);
        let block = self.block(vars, None, None, indent);
        self.tree.dead -= usize::from(dead);
        block
    }

    /// A braced block. `first` is written before the generated statements, and `ret` asks for a
    /// final `return`.
    fn block(
        &mut self,
        vars: &mut Vec<Var>,
        first: Option<Id>,
        ret: Option<&Ty>,
        indent: usize,
    ) -> Id {
        let mark = vars.len();
        let pad = "    ".repeat(indent);
        let mut parts: Vec<Part> = vec!["{\n".into()];
        let mut statements = Vec::new();
        let mut members = Vec::new();

        if let Some(first) = first {
            parts.extend([pad.clone().into(), first.into(), ";\n".into()]);
            statements.push(first);
        }

        for _ in 0..self.bytes.below(5) {
            let mut after = Vec::new();
            let (node, end) = self.statement(vars, &mut after, indent);

            parts.extend([pad.clone().into(), node.into(), end.into()]);
            statements.push(node);

            for trace in after {
                parts.extend([pad.clone().into(), trace.into(), ";\n".into()]);
                statements.push(trace);
            }

            if self.tree.nodes[node].tag == "Code_Declaration" {
                members.push(node);
            }
        }

        if let Some(ty) = ret {
            let value = self.expr(ty, vars);
            let written = self.operand(&value);
            let mut inner: Vec<Part> = vec!["return ".into()];
            inner.extend(written);
            let node = self.tree.add("Code_Return", inner);
            // Nothing else lists a return's value, so its argument is where it is compared.
            let argument = self.argument(value.node, None);
            self.tree.nodes[argument].fields[0].1 = Expect::Node(value.node);
            self.tree
                .field(node, "arguments_unsorted", Expect::Nodes(vec![argument]));
            parts.extend([pad.into(), node.into(), ";\n".into()]);
            statements.push(node);
        }

        parts.push(format!("{}}}", "    ".repeat(indent - 1)).into());
        vars.truncate(mark);

        let node = self.tree.add("Code_Block", parts);
        self.tree.field(node, "block_type", Expect::Int(1));
        self.tree
            .field(node, "statements", Expect::Nodes(statements));
        self.tree.field(node, "members", Expect::Nodes(members));
        node
    }

    /// `x = value` or `x += value` on a local.
    fn assignment(&mut self, vars: &[Var]) -> Option<Id> {
        let targets: Vec<Var> = vars
            .iter()
            .filter(|v| v.assignable && !matches!(v.ty, Ty::Struct(_)))
            .cloned()
            .collect();

        if targets.is_empty() {
            return None;
        }

        let var = targets[self.bytes.below(targets.len())].clone();
        let (op, code) = if var.ty == Ty::Int && self.bytes.flag() {
            [(" += ", 145), (" -= ", 146)][self.bytes.below(2)]
        } else {
            (" = ", 61)
        };
        let left = self.ident(&var.name, Some(var.decl), Some(var.ty.name()));
        // Strings are written into a string literal, so an inserted one has no quotes.
        let value = if var.ty == Ty::Str {
            let found: Vec<Var> = vars.iter().filter(|v| v.ty == Ty::Str).cloned().collect();
            let from = found[self.bytes.below(found.len())].clone();
            self.ident(&from.name, Some(from.decl), Some("string".into()))
        } else {
            self.expr(&var.ty, vars).node
        };
        let node = self.tree.add(
            "Code_Binary_Operator",
            vec![left.into(), op.into(), value.into()],
        );
        self.tree.field(node, "operator_type", Expect::Int(code));
        self.tree.field(node, "left", Expect::Node(left));
        self.tree.field(node, "right", Expect::Node(value));
        Some(node)
    }

    /// Leave `node` out of the tree: its text is used, and it is no node of the program.
    fn forget(&mut self, node: Id) {
        self.tree.nodes[node].forgotten = true;

        for i in 0..self.tree.nodes[node].parts.len() {
            if let Part::Node(child) = self.tree.nodes[node].parts[i] {
                self.forget(child);
            }
        }
    }

    /// One statement, and what ends it. Lines before it (a trace) go into `before`.
    fn statement(
        &mut self,
        vars: &mut Vec<Var>,
        after: &mut Vec<Id>,
        indent: usize,
    ) -> (Id, &'static str) {
        let choice = if indent > 3 {
            self.bytes.below(3)
        } else {
            self.bytes.below(15)
        };

        match choice {
            8 => {
                if let Some(node) = self.assignment(vars) {
                    let written = self.tree.text(node);
                    // A call written in a string has no node, so it would run unreported.
                    let as_code = self.bytes.flag() || written.contains(['"', '(']);
                    let expression = if as_code {
                        let code = self
                            .tree
                            .add("Code_Directive_Code", vec!["#code ".into(), node.into()]);
                        self.tree.field(code, "expression", Expect::Node(node));
                        code
                    } else {
                        // Text inserted as a string has its own positions: only the string is here.
                        let written = format!("{};", self.tree.text(node));
                        self.forget(node);
                        let string = self
                            .tree
                            .add("Code_Literal", vec![format!("\"{written}\"").into()]);
                        self.tree.field(string, "value_type", Expect::Int(2));
                        self.tree.field(string, "_string", Expect::Str(written));
                        self.tree.typed(string, "string")
                    };
                    let insert = self.tree.add(
                        "Code_Directive_Insert",
                        vec!["#insert ".into(), expression.into()],
                    );
                    self.tree
                        .field(insert, "expression", Expect::Node(expression));
                    self.tree.field(insert, "expansion", Expect::Skip);
                    return (insert, ";\n");
                }
            }
            9 if !self.macros.is_empty() => {
                if let Some(node) = self.assignment(vars) {
                    let (decl, name) = self.macros[self.bytes.below(self.macros.len())].clone();
                    let callee = self.ident(&name, Some(decl), None);
                    let code = self
                        .tree
                        .add("Code_Directive_Code", vec!["#code ".into(), node.into()]);
                    self.tree.field(code, "expression", Expect::Node(node));
                    let argument = self.argument(code, None);
                    self.tree.nodes[argument].fields[0].1 = Expect::Node(code);
                    let call = self.tree.add(
                        "Code_Procedure_Call",
                        vec![callee.into(), "(".into(), code.into(), ")".into()],
                    );
                    self.tree
                        .field(call, "procedure_expression", Expect::Node(callee));
                    self.tree
                        .field(call, "arguments_unsorted", Expect::Nodes(vec![argument]));
                    self.tree
                        .field(call, "arguments_sorted", Expect::Nodes(vec![code]));
                    self.tree.field(
                        call,
                        "resolved_procedure_expression",
                        Expect::Tag("Code_Procedure_Header"),
                    );
                    self.tree.field(call, "macro_expansion_block", Expect::Skip);
                    return (call, ";\n");
                }
            }
            10 => {
                let value = self.bytes.flag();
                let condition = self
                    .tree
                    .add("Code_Literal", vec![value.to_string().into()]);
                self.tree.field(condition, "value_type", Expect::Int(3));
                self.tree
                    .field(condition, "_s64", Expect::Int(value.into()));
                self.tree.typed(condition, "bool");
                let then_block = self.block_if(!value, vars, indent + 1);
                let else_block = self.block_if(value, vars, indent + 1);
                let node = self.tree.add(
                    "Code_If",
                    vec![
                        "#if ".into(),
                        condition.into(),
                        " ".into(),
                        then_block.into(),
                        " else ".into(),
                        else_block.into(),
                    ],
                );
                self.tree.field(node, "condition", Expect::Node(condition));
                self.tree
                    .field(node, "then_block", Expect::Node(then_block));
                self.tree
                    .field(node, "else_block", Expect::Node(else_block));
                // `IS_STATIC`, and `EVALUATED_AS_TRUE`.
                self.tree.field(node, "if_flags", Expect::Int(0x4));
                self.tree
                    .field(node, "static_if_flags", Expect::Int(value.into()));
                return (node, "\n");
            }
            11 => {
                let name = self.name("l");
                let parameter = self.declaration("q", &Ty::Int, true, None, false);
                let header = self.tree.add(
                    "Code_Procedure_Header",
                    vec!["(".into(), parameter.into(), ") => q".into()],
                );
                self.tree.nodes[header].opaque = true;
                let node = self.tree.add(
                    "Code_Declaration",
                    vec![format!("{name} := ").into(), header.into()],
                );
                self.tree.nodes[node].name = name.clone();
                self.tree.field(node, "name", Expect::Str(name));
                self.tree.field(node, "expression", Expect::Node(header));
                self.forget(parameter);
                return (node, ";\n");
            }
            12 => {
                // A member of an enum or of a namespace.
                let enums = self.enums.len();
                let total = enums + self.spaced.len();

                if total > 0 {
                    let picked = self.bytes.below(total);
                    let (owner, owner_name, member, member_name, ty) = if picked < enums {
                        let (decl, name, members) = self.enums[picked].clone();
                        let (member, id) = members[self.bytes.below(members.len())].clone();
                        (decl, name.clone(), id, member, name)
                    } else {
                        let (decl, name, _, member, id) = self.spaced[picked - enums].clone();
                        (decl, name, id, member, "s64".to_string())
                    };
                    let left = self.ident(&owner_name, Some(owner), None);
                    let right = self.ident(&member_name, Some(member), Some(ty.clone()));
                    let value = self.binary_node(left, ".", 46, right, None);
                    self.tree.typed(value, ty.clone());
                    let name = self.name("e");
                    let node = self.tree.add(
                        "Code_Declaration",
                        vec![format!("{name} := ").into(), value.into()],
                    );
                    self.tree.nodes[node].name = name.clone();
                    self.tree.field(node, "name", Expect::Str(name));
                    self.tree.field(node, "expression", Expect::Node(value));
                    self.tree.typed(node, ty);
                    return (node, ";\n");
                }
            }
            13 => {
                let found: Vec<Var> = vars
                    .iter()
                    .filter(|v| matches!(v.ty, Ty::Struct(i) if self.operators.contains(&i)))
                    .cloned()
                    .collect();

                if !found.is_empty() {
                    let var = found[self.bytes.below(found.len())].clone();
                    let ty = var.ty.clone();
                    let left = self.ident(&var.name, Some(var.decl), Some(ty.name()));
                    let right = self.ident(&var.name, Some(var.decl), Some(ty.name()));
                    let value = self.binary_node(left, " + ", 43, right, Some(&ty));
                    let name = self.name("o");
                    let node = self.declaration(&name, &ty, false, Some(value), false);
                    self.tree.field(node, "flags", Expect::Int(0));
                    vars.push(Var {
                        name,
                        ty,
                        decl: node,
                        assignable: true,
                    });
                    return (node, ";\n");
                }
            }
            14 => {
                if let Some(node) = self.assignment(vars) {
                    return (node, ";\n");
                }
            }
            1 => {
                if let Some(node) = self.assignment(vars) {
                    return (node, ";\n");
                }
            }
            2 => {
                let ty = self.scalar();

                if let Some(call) = self.call(&ty, vars) {
                    return (call, ";\n");
                }
            }
            3 => {
                let condition = self.expr(&Ty::Bool, vars);
                // A condition without a name or a call is the compiler's to fold.
                let constant = !self.runs(condition.node);
                let then_block = self.block_if(constant, vars, indent + 1);
                let mut parts: Vec<Part> = vec![
                    "if ".into(),
                    condition.node.into(),
                    " ".into(),
                    then_block.into(),
                ];
                let else_block = self
                    .bytes
                    .flag()
                    .then(|| self.block_if(constant, vars, indent + 1));

                if let Some(e) = else_block {
                    parts.extend([" else ".into(), e.into()]);
                }

                let node = self.tree.add("Code_If", parts);
                self.tree
                    .field(node, "condition", Expect::Node(condition.node));
                self.tree
                    .field(node, "then_block", Expect::Node(then_block));

                if let Some(e) = else_block {
                    self.tree.field(node, "else_block", Expect::Node(e));
                }

                return (node, "\n");
            }
            4 => {
                let condition = self.tree.add("Code_Literal", vec!["false".into()]);
                self.tree.field(condition, "value_type", Expect::Int(3));
                self.tree.typed(condition, "bool");
                let body = self.block_if(true, vars, indent + 1);
                let node = self.tree.add(
                    "Code_While",
                    vec!["while ".into(), condition.into(), " ".into(), body.into()],
                );
                self.tree.field(node, "condition", Expect::Node(condition));
                self.tree.field(node, "block", Expect::Node(body));
                return (node, "\n");
            }
            5 => {
                // Few turns, so that calls inside nested loops stay quick to run.
                let low = self.small(2);
                let high = self.small(3);
                let reverse = self.bytes.below(4) == 3;
                let head = if reverse {
                    "for < "
                } else {
                    "for "
                };
                let name = self.name("i");
                let iterator = self.tree.add("Code_Declaration", vec![name.clone().into()]);
                self.tree.nodes[iterator].name = name.clone();
                self.tree.field(iterator, "name", Expect::Str(name.clone()));
                self.tree.field(iterator, "flags", Expect::Int(0x8));
                self.tree.typed(iterator, "s64");

                let mark = vars.len();
                vars.push(Var {
                    name,
                    ty: Ty::Int,
                    decl: iterator,
                    assignable: false,
                });
                let body = self.block(vars, None, None, indent + 1);
                vars.truncate(mark);

                let node = self.tree.add(
                    "Code_For",
                    vec![
                        head.into(),
                        iterator.into(),
                        ": ".into(),
                        low.into(),
                        "..".into(),
                        high.into(),
                        " ".into(),
                        body.into(),
                    ],
                );
                self.tree
                    .field(node, "iteration_expression", Expect::Node(low));
                self.tree
                    .field(node, "iteration_expression_right", Expect::Node(high));
                self.tree.field(node, "block", Expect::Node(body));
                self.tree.field(node, "ident_decl", Expect::Node(iterator));
                self.tree.field(node, "index_decl", Expect::Skip);
                self.tree.field(node, "ident_it", Expect::Skip);
                self.tree.field(node, "ident_it_index", Expect::Skip);
                self.tree.field(
                    node,
                    "for_flags",
                    Expect::Int(if reverse {
                        2
                    } else {
                        0
                    }),
                );
                return (node, "\n");
            }
            6 => {
                let body = self.block(vars, None, None, indent + 1);

                if self.bytes.flag() {
                    let node = self
                        .tree
                        .add("Code_Defer", vec!["defer ".into(), body.into()]);
                    self.tree.field(node, "block", Expect::Node(body));
                    return (node, "\n");
                }

                return (body, "\n");
            }
            7 if !self.structs.is_empty() => {
                let ty = Ty::Struct(self.bytes.below(self.structs.len()));
                let name = self.name("s");
                let value = self.bytes.flag().then(|| self.literal(&ty));
                let node = self.declaration(&name, &ty, value.is_none(), value, false);
                self.tree.field(node, "flags", Expect::Int(0));
                vars.push(Var {
                    name,
                    ty,
                    decl: node,
                    assignable: true,
                });
                return (node, ";\n");
            }
            _ => {}
        }

        // A declaration, with its type traced.
        let ty = if self.in_poly && self.bytes.flag() {
            Ty::Poly
        } else {
            self.scalar()
        };
        let value = self.expr(&ty, vars);
        let name = self.name("v");
        let written = ty != Ty::Poly && self.bytes.below(4) == 3;
        let node = self.declaration(&name, &ty, written, Some(value.node), false);
        self.tree.field(node, "flags", Expect::Int(0));

        let trace = self.traces.len();
        let call = self.tree.add(
            "Code_Procedure_Call",
            vec![format!("print(\"T {trace} %\\n\", type_of({name}))").into()],
        );
        self.tree.nodes[call].opaque = true;
        after.push(call);
        self.traces.push((trace, node));

        vars.push(Var {
            name,
            ty,
            decl: node,
            assignable: true,
        });
        (node, ";\n")
    }
}

/// An expression and whether it is an operation, which needs parentheses as an operand.
struct Expr {
    node: Id,
    compound: bool,
}

impl Expr {
    fn atom(node: Id) -> Self {
        Expr {
            node,
            compound: false,
        }
    }
}
