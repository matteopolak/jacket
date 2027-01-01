//! Random programs that compile and run, written as the tree the compiler should report for them.
//!
//! Each procedure prints which it is, and the types of its arguments, when it runs; each call passes
//! a number of its own. So what a run prints says which procedure every call reached.

mod declarations;
mod expressions;
mod statements;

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
