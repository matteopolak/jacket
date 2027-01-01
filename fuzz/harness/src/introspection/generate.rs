//! Random programs that compile and run, written as the tree the compiler should report for them.
//!
//! Each procedure prints which it is, and the types of its arguments, when it runs; each call passes
//! a number of its own. So what a run prints says which procedure every call reached.

mod constructs;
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
    /// `[n] int`.
    Array(usize),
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
            Ty::Array(n) => format!("[{n}] s64"),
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
    /// 1 for `$name`, 2 for `$$name`.
    bake: usize,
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
    /// Procedures whose name is theirs alone.
    pub procedures: Vec<String>,
    /// What `type_info` should say of each struct, as `main` prints it.
    pub infos: Vec<String>,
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
    infos: Vec<String>,
    groups: Groups,
    /// The parts of each of `FILES`, and which one is being written.
    parts: [Vec<Part>; 3],
    file: usize,
    /// Variadic procedures, and procedures with several return values: declaration and name.
    variadics: Vec<(Id, String)>,
    multiples: Vec<(Id, String)>,
    /// Names the statement just written declares, besides itself.
    declared: Vec<Id>,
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

/// Prints what `type_info` says of a struct.
const SHOW: &str = "show :: (info: *Type_Info_Struct) {
    print(\"I %\", info.name);
    for info.members print(\" %:%\", it.name, it.type.type);
    for info.members for note: it.notes print(\" %@%\", it.name, note);
    for info.notes print(\" @%\", it);
    print(\"\\n\");
}
";

/// Where each top-level declaration starts and ends among its file's parts.
type Groups = [Vec<(usize, usize)>; 3];

pub fn program(data: &[u8]) -> Program {
    build(data, false)
}

/// The files of `program(data)` with each file's declarations written in the opposite order, and
/// declarations nothing uses added between them.
pub fn reordered(data: &[u8]) -> Files {
    build(data, true).files
}

fn build(data: &[u8], moved: bool) -> Program {
    let mut g = Gen {
        bytes: Bytes {
            data,
            at: 0,
        },
        tree: Tree::default(),
        parts: Default::default(),
        groups: Default::default(),
        file: 0,
        macros: Vec::new(),
        variadics: Vec::new(),
        multiples: Vec::new(),
        declared: Vec::new(),
        spaced: Vec::new(),
        enums: Vec::new(),
        operators: Vec::new(),
        top: Vec::new(),
        infos: Vec::new(),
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

    let mut parts = std::mem::take(&mut g.parts);

    if moved {
        for (file, (parts, groups)) in parts.iter_mut().zip(&g.groups).enumerate() {
            reorder(file, parts, groups);
        }
    }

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
        procedures: g
            .procs
            .iter()
            .filter(|p| !p.overloaded)
            .map(|p| p.name.clone())
            .collect(),
        infos: g.infos,
        procs: g.bodies,
        traces: g.traces,
    }
}

/// Reverse the declarations of a file, and add an unused one before each.
fn reorder(file: usize, parts: &mut Vec<Part>, groups: &[(usize, usize)]) {
    let (Some(&(start, _)), Some(&(_, end))) = (groups.first(), groups.last()) else {
        return;
    };
    let mut rest = parts.split_off(start);
    let tail = rest.split_off(end - start);
    let mut taken: Vec<Vec<Part>> = Vec::new();

    for &(from, to) in groups.iter().rev() {
        taken.push(rest.split_off(from - start));
        debug_assert_eq!(rest.len(), from - start, "{to}");
    }

    for (i, group) in taken.into_iter().enumerate() {
        parts.push(
            format!("unused_{file}_{i} :: (x: int) -> int {{ y := x * 2; return y; }}\n").into(),
        );
        parts.extend(group);
    }

    parts.extend(tail);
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
        self.write(SHOW);
        let calls: String = (0..self.structs.len())
            .map(|i| format!(" show(type_info(S{i}));"))
            .collect();
        self.write(format!("show_all :: () {{{calls} }}\n"));
        self.main();
    }

    /// What was written since the last group is a declaration.
    fn end_group(&mut self) {
        // `more.jai` starts with a declaration; the other files with their imports.
        let header = usize::from(self.file != 1);
        let from = self.groups[self.file].last().map_or(header, |g| g.1);
        let to = self.parts[self.file].len();

        if to > from {
            self.groups[self.file].push((from, to));
        }
    }

    fn write(&mut self, part: impl Into<Part>) {
        self.parts[self.file].push(part.into());
    }

    /// Some of each kind of top-level declaration, in the current file.
    fn declarations(&mut self) {
        for _ in 0..self.bytes.below(3) {
            self.constant();
            self.end_group();
        }

        for _ in 0..self.bytes.below(2) {
            self.enumeration();
            self.end_group();
        }

        for _ in 0..usize::from(self.file == 2) + self.bytes.below(2) {
            self.structure();
            self.end_group();
        }

        if self.bytes.below(3) == 2 {
            self.operator_overload();
            self.end_group();
        }

        if self.bytes.below(3) == 2 {
            self.namespace();
            self.end_group();
        }

        if self.bytes.below(3) == 2 {
            self.macro_with_code();
            self.end_group();
        }

        if self.bytes.below(3) == 2 {
            self.variadic();
            self.end_group();
        }

        if self.bytes.below(3) == 2 {
            self.several_returns();
            self.end_group();
        }

        for _ in 0..self.bytes.below(3) {
            let overloaded = self.bytes.below(4) == 3;
            self.procedure(false, overloaded);
            self.end_group();
        }

        for _ in 0..self.bytes.below(2) {
            self.procedure(true, false);
            self.end_group();
        }
    }

    fn name(&mut self, prefix: &str) -> String {
        self.names += 1;
        format!("{prefix}{}", self.names)
    }

    /// A `type_of` trace of the declaration `node`, named `name`.
    fn trace(&mut self, name: &str, node: Id) -> Id {
        let trace = self.traces.len();
        let call = self.tree.add(
            "Code_Procedure_Call",
            vec![format!("print(\"T {trace} %\\n\", type_of({name}))").into()],
        );
        self.tree.nodes[call].opaque = true;
        self.traces.push((trace, node));
        call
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
            Ty::Array(_) | Ty::Poly => unreachable!("a literal has a concrete type"),
        };

        let node = self.tree.add("Code_Literal", vec![text.into()]);
        self.tree.field(node, "value_type", Expect::Int(value_type));
        self.tree.field(node, field, value);
        self.tree.field(node, "value_flags", Expect::Int(flags));
        // Nothing says whether a float literal is the `float32` its variable takes.
        let written = if *ty == Ty::Float {
            "float?".to_string()
        } else {
            ty.name()
        };
        self.tree.typed(node, written)
    }

    /// An integer literal below `limit`.
    fn small(&mut self, limit: usize) -> Id {
        let value = self.bytes.below(limit);
        self.number(value)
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
        if let Ty::Array(length) = ty {
            return self.array_type(*length);
        }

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
