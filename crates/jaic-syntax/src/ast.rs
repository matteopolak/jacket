//! Syntax tree. Types are ordinary expressions (as in Jai), so `*T`, `[]T`,
//! `struct {..}` and procedure headers all live in `ExprKind`. Semantic
//! analysis decides whether an expression denotes a type or a value.
//!
//! The tree is immutable after parsing. Declarations that sema needs to
//! identify (procedures, structs, enums, declarations) carry an `AstId`,
//! unique across the whole compilation, so per-instance results can be kept in
//! side tables (polymorphic procedures are checked once per instantiation).
use structeq::StructEq;

use crate::few::Few;
use crate::intern::Sym;
use crate::source::Span;
mod asm;
mod assert;
mod decl_value;
mod flags;
mod parens;
mod proc_body;
pub mod relocate;
pub use parens::Parens;
mod spelling;
mod sync_check;
pub mod walk;
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

pub use asm::{
    AsmBlock, AsmDecl, AsmEvex, AsmInst, AsmItem, AsmMem, AsmMemTerm, AsmOperand, AsmPin, AsmSize,
};
pub use assert::{AssertCond, AssertStmt};
pub use decl_value::DeclValue;
pub use flags::{CallHintFlag, CheckBits, ProcBits, ProcFlags, StructBits, StructFlags};
pub use proc_body::BodyFindings;
use proc_body::ProcBody;
pub use spelling::Spelling;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// Identifies a declaration or expression node across the whole compilation; see [`AstId::fresh`].
pub struct AstId(pub u32);

/// Ids a thread takes from `NEXT_AST_BLOCK` at a time, so `fresh` rarely touches the atomic.
const AST_BLOCK: u32 = 256;

/// The first id of the next unclaimed block, for every thread.
static NEXT_AST_BLOCK: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// The next id this thread hands out, and the end of its block.
    static AST_IDS: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
}

/// Ids are numbered in the order nodes were made, so two trees of the same text differ in
/// them: they always compare equal.
impl<Cx: ?Sized> StructEq<Cx> for AstId {
    fn struct_eq(&self, _: &Self, _: &Cx) -> bool {
        true
    }
}

impl AstId {
    /// An id no other node of the process has. Numbers follow thread timing, so nothing may
    /// depend on their order.
    pub fn fresh() -> AstId {
        AST_IDS.with(|ids| {
            let (mut next, mut end) = ids.get();

            if next == end {
                next = NEXT_AST_BLOCK.fetch_add(AST_BLOCK, Ordering::Relaxed);
                end = next + AST_BLOCK;

                // Under `JAIC_ID_SCRAMBLE`, each block starts after a seeded gap.
                if let Some(seed) = crate::knobs::id_scramble() {
                    next += crate::knobs::scramble_gap(seed, u64::from(next), 64);
                }
            }

            ids.set((next + 1, end));
            AstId(next)
        })
    }
}

#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq)]
#[struct_eq(crate::parser::Compare)]
/// A name as written, with where.
pub struct Ident {
    pub name: Sym,
    pub span: Span,
}

#[derive(Clone, Debug, StructEq, PartialEq)]
#[struct_eq(crate::parser::Compare)]
/// An `@note` annotation: its text without the `@`, and where it is.
pub struct Note {
    pub text: Arc<str>,
    pub span: Span,
}

impl Note {
    /// Whether this is the note `@name`.
    pub fn is(&self, name: &str) -> bool {
        self.text.trim() == name
    }

    /// The text of the note `@name("text")`; `None` for any other note.
    pub fn string_argument(&self, name: &str) -> Option<&str> {
        let rest = self.text.trim().strip_prefix(name)?;
        rest.strip_prefix("(\"")?.strip_suffix("\")")
    }
}

/// The `@note` annotations of a statement or declaration. Nearly always empty, so it is a single
/// pointer (null when empty) rather than a `Vec`'s three words; it reads as a `[Note]` slice.
#[derive(Clone, Debug, StructEq, Default, PartialEq)]
#[struct_eq(crate::parser::Compare)]
// A `Box<[Note]>` would be two words; the `Box<Vec<_>>` is the thin pointer this type exists for.
#[allow(clippy::box_collection)]
pub struct Notes(Option<Box<Vec<Note>>>);

impl Notes {
    /// Wraps `notes`, allocating nothing when it is empty.
    pub fn new(notes: Vec<Note>) -> Notes {
        Notes::from(notes)
    }

    /// Appends `notes`, after the ones already held.
    pub fn extend(&mut self, notes: impl IntoIterator<Item = Note>) {
        let mut all = self.0.take().map_or_else(Vec::new, |notes| *notes);

        all.extend(notes);
        *self = Notes::from(all);
    }
}

impl From<Vec<Note>> for Notes {
    fn from(notes: Vec<Note>) -> Notes {
        Notes(if notes.is_empty() {
            None
        } else {
            Some(Box::new(notes))
        })
    }
}

impl std::ops::Deref for Notes {
    type Target = [Note];

    fn deref(&self) -> &[Note] {
        match &self.0 {
            Some(notes) => notes,
            None => &[],
        }
    }
}

impl<'a> IntoIterator for &'a Notes {
    type IntoIter = std::slice::Iter<'a, Note>;
    type Item = &'a Note;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// An integer literal's magnitude. Stored as two `u64` words so that `ExprKind` needs only 8-byte
/// alignment (a `u128` field would align every `Expr` to 16 bytes).
#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq)]
#[struct_eq(crate::parser::Compare)]
pub struct Int128([u64; 2]);

impl Int128 {
    /// Packs `value` into its two words.
    pub fn new(value: u128) -> Int128 {
        Int128([value as u64, (value >> 64) as u64])
    }

    /// The value as a `u128`.
    pub fn get(self) -> u128 {
        self.0[0] as u128 | (self.0[1] as u128) << 64
    }
}

// Expressions

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// An expression, which may denote a type or a value; sema decides which.
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
    /// The outermost parentheses written around the expression: `(a + b)`. [`Expr::span`]
    /// leaves them out, so a rule about how code was written reads this instead of the source
    /// text.
    pub parens: Option<Parens>,
}

impl Expr {
    /// An expression of `kind` at `span`, with no parentheses recorded.
    pub fn new(kind: ExprKind, span: Span) -> Self {
        Self {
            kind,
            span,
            parens: None,
        }
    }

    /// The `a.b.c` spelling of a name path, or `None` when the expression is anything else.
    pub fn path_string(&self) -> Option<String> {
        match &self.kind {
            ExprKind::Ident(name) => Some(name.as_str().to_string()),
            ExprKind::Member(base, member) => {
                Some(format!("{}.{}", base.path_string()?, member.name.as_str()))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq, Hash)]
#[struct_eq(crate::parser::Compare)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    /// `>>,logical`: a right shift that fills with zeros whatever the type's sign.
    ShrLogical,
    Rotl,
    Rotr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq, Hash)]
#[struct_eq(crate::parser::Compare)]
pub enum UnOp {
    Neg,
    /// Unary plus (accepted and ignored).
    Plus,
    Not,
    BitNot,
    /// `*x`: address-of in value position, pointer type in type position.
    Star,
    /// `<< x` or `x.*`: dereference.
    Deref,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// An argument of a call or a field of a struct literal, with its modifiers.
pub struct Arg {
    /// `name = value` named argument / struct literal field.
    pub name: Option<Ident>,
    /// Non-identifier field target in a literal: `.{values[1] = 7, base.init = f}` (then `name` is `None`).
    pub target: Option<Box<Expr>>,
    /// Written after `,,` in a call: temporary context change (`f(x,, allocator = temp)`).
    pub context: bool,
    /// `..value` spreads an array into variadic arguments.
    pub spread: bool,
    pub value: Expr,
}

#[derive(Clone, Copy, Debug, StructEq, Default, PartialEq, Eq)]
#[struct_eq(crate::parser::Compare)]
/// The options written after `cast`: `cast,no_check`, `cast,force`, and `cast,trunc` (any other
/// option spelling is read as `trunc`).
pub struct CastFlags {
    pub no_check: bool,
    pub truncate: bool,
    pub force: bool,
}

#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq)]
#[struct_eq(crate::parser::Compare)]
pub enum CallHint {
    None,
    Inline,
    NoInline,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub enum ArraySize {
    /// `[N] T` (N may be a `$N` polymorphic variable).
    Fixed(Box<Expr>),
    /// `[] T`
    View,
    /// `[..] T`
    Resizable,
}

#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq)]
#[struct_eq(crate::parser::Compare)]
pub enum TypeModifier {
    /// `#type T`
    Plain,
    /// `#type,distinct T`
    Distinct,
    /// `#type,isa T`
    Isa,
}

/// What a bake directive does with the call it is written on.
#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq, Hash)]
#[struct_eq(crate::parser::Compare)]
pub enum BakeKind {
    /// `#bake_arguments`: a procedure with some arguments fixed.
    Arguments,
    /// `#bake_constants`: a polymorph with some constants fixed.
    Constants,
    /// `#dynamic_specialize`: a polymorphic struct instantiated, in compile-time code, with the
    /// values its arguments have when it runs.
    DynamicSpecialize,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// What an expression is. Types are expressions too, so type syntax (`*T`, `[] T`, `struct {}`,
/// procedure headers) is here as well.
pub enum ExprKind {
    Ident(Sym),
    /// `$T` introduces a polymorphic variable; `$$x` is a baked argument
    /// (`baked` = true when `$$`).
    PolyVar {
        name: Sym,
        baked: bool,
    },
    /// `$T/Interface` or `$T/interface Interface` restriction.
    PolyRestricted {
        name: Sym,
        restriction: Box<Expr>,
        /// Written `$T/interface Interface`, not `$T/Interface`.
        interface: bool,
    },
    /// An integer literal and how it was written.
    Int(Int128, Spelling),
    /// A float literal, how many digits it asked for and how it was written.
    Float(f64, crate::lexer::FloatLiteralPrecision, Spelling),
    Str(Arc<[u8]>),
    Bool(bool),
    Null,
    /// `---`
    Uninit,
    Context,
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Unary(UnOp, Box<Expr>),
    Call {
        callee: Box<Expr>,
        args: Vec<Arg>,
        hint: CallHint,
    },
    /// An assignment used as a value (`a = b += 1;`, `-(a = b)`): the target after it runs.
    Assign {
        op: AssignOp,
        target: Box<Expr>,
        value: Box<Expr>,
    },
    /// `a.b`
    Member(Box<Expr>, Ident),
    /// `.FOO`: enum member whose type comes from context.
    InferredMember(Ident),
    Index(Box<Expr>, Box<Expr>),
    /// `cast(T) x`, `cast,no_check(T) x`. `ty == None` is `xx x`.
    Cast {
        ty: Option<Box<Expr>>,
        value: Box<Expr>,
        flags: CastFlags,
    },
    /// `ifx c then a else b`; `then_value == None` means the condition value is reused.
    /// `#ifx` sets `is_static` (the condition is a compile-time constant).
    /// `else_value == None` is `ifx c then a` (the type's zero value when false).
    Ifx {
        cond: Box<Expr>,
        then_value: Option<Box<Expr>>,
        else_value: Option<Box<Expr>>,
        is_static: bool,
    },
    /// `T.{...}` / `.{...}`
    StructLit {
        ty: Option<Box<Expr>>,
        fields: Vec<Arg>,
    },
    /// `T.[...]` / `.[...]`
    ArrayLit {
        ty: Option<Box<Expr>>,
        elems: Vec<Expr>,
    },
    ArrayType {
        size: ArraySize,
        elem: Box<Expr>,
    },
    /// A procedure header without a body (a procedure type).
    ProcType(Arc<ProcHeader>),
    /// A procedure literal (header + body, or a foreign/compiler declaration).
    Proc(Arc<ProcLit>),
    /// Short lambda: `x => x + 1`, `(a, b) => { ... }`. Parameter types are usually absent.
    Lambda {
        header: Arc<ProcHeader>,
        body: Box<Expr>,
    },
    /// A block in value position: `#ifx c { ...; value } else { ... }`, lambda bodies.
    Block(Box<Block>),
    Struct(Arc<StructLit>),
    Enum(Arc<EnumLit>),
    TypeDirective {
        modifier: TypeModifier,
        ty: Box<Expr>,
        /// `#from(A, B)` after the type: types whose values a distinct type takes as its own bits.
        from: Vec<Expr>,
    },
    /// `#run expr` or `#run { ... }`.
    Run {
        body: Arc<RunBody>,
        flags: Vec<Ident>,
    },
    /// `#code expr`, `#code { ... }`; the flag is `#code,typed`, which typechecks an expression
    /// where it is written.
    Code(Arc<CodeBody>, bool),
    /// `#insert expr` in expression position. `scope` is the `,scope(x)` operand;
    /// `replacements` are the `(remove = ..., break = ...)` arguments before the code.
    Insert(Box<InsertExpr>),
    /// `#char "x"`
    Char(u32),
    /// `#location(expr)` (`None` = location of the directive itself).
    Location(Option<Box<Expr>>),
    CallerLocation,
    CallerCode,
    /// A `#scope_*` directive naming a scope as a `Scope` value.
    ScopeValue(ScopeValue),
    File,
    Line,
    Filepath,
    ProcedureName(Option<Box<Expr>>),
    This,
    CompileTime,
    /// `#bake_arguments f(a = 1)`, `#bake_constants f(T = int)` or
    /// `#dynamic_specialize P(n = count)`.
    Bake {
        callee: Box<Expr>,
        args: Vec<Arg>,
        kind: BakeKind,
    },
    /// `#procedure_of_call f(x)`
    ProcedureOfCall(Box<Expr>),
    /// `#exists(query)`, or `#exists(query, other)`: the answer is the query's; `other` must be
    /// a valid expression, and is checked (and reported on) as any expression is.
    Exists(Box<Expr>, Option<Box<Expr>>),
    /// `#bytes "..."` or `#bytes .[...]`
    Bytes(Box<Expr>),
    /// `#placeholder`-style or unrecognized directive with an optional operand.
    UnknownDirective(Box<UnknownDirective>),
    /// `` `x ``: refer to the macro caller's scope.
    Backtick(Box<Expr>),
    /// `#asm { ... }`: x86-64 instructions over Jai variables (lowered by `sema::asm`).
    Asm(Arc<AsmBlock>),
}

/// The payload of `ExprKind::Insert`, boxed because it is rare and large.
#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct InsertExpr {
    pub value: Expr,
    pub flags: Vec<Ident>,
    pub scope: Option<Expr>,
    pub replacements: Vec<Arg>,
}

/// What the compiler makes of a directive the parser keeps as a generic node, decided once from
/// its name when it is parsed.
#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq)]
#[struct_eq(crate::parser::Compare)]
pub enum DirectiveKind {
    /// `#Context`: the program's context type.
    Context,
    /// `#jaic_type long_double`: a type only jaic has.
    JaicType,
    /// `#poke_name module name`.
    PokeName,
    /// `#library`, `#system_library`, `#foreign_library`, `#foreign_system_library`.
    Library {
        /// The `system` spellings, which link against the system's copy.
        system: bool,
    },
    Other,
}

impl DirectiveKind {
    /// The kind of the directive spelled `name` (without the `#`); `Other` for any name not listed.
    pub fn of(name: &str) -> Self {
        match name {
            "Context" => DirectiveKind::Context,
            "jaic_type" => DirectiveKind::JaicType,
            "poke_name" => DirectiveKind::PokeName,
            "library" | "foreign_library" => DirectiveKind::Library {
                system: false,
            },
            "system_library" | "foreign_system_library" => DirectiveKind::Library {
                system: true,
            },
            _ => DirectiveKind::Other,
        }
    }

    /// Whether this is one of the `#library` forms.
    pub fn is_library(self) -> bool {
        matches!(self, DirectiveKind::Library { .. })
    }
}

/// The payload of `ExprKind::UnknownDirective`, boxed because it is rare and large.
#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct UnknownDirective {
    pub name: Ident,
    pub kind: DirectiveKind,
    /// `#library,system,link_always "x"`: the comma flags.
    pub flags: Vec<Ident>,
    pub operand: Option<Expr>,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub enum RunBody {
    Expr(Expr),
    Block(Block),
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub enum CodeBody {
    Expr(Expr),
    /// An unbraced statement; unlike Block, it does not introduce a lexical scope.
    Stmt(Stmt),
    Block(Block),
    /// `#code,null`, the empty code: it holds a `null` expression as its place, which is not
    /// the code `#code null`.
    Null(Expr),
}

// Procedures

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// A procedure parameter, or a `#module_parameters` entry.
pub struct Param {
    pub name: Option<Ident>,
    /// `$name: T` (the parameter's value must be a compile-time constant).
    pub baked: bool,
    /// `$$name: T`: baked when the call's argument is a constant, else a runtime parameter.
    pub auto_bake: bool,
    pub using: bool,
    /// `using,except(x) q: T`
    pub using_filter: Option<UsingFilter>,
    /// `#discard` parameter flag (the argument is not evaluated when unused).
    pub discard: bool,
    /// `..` variadic: `args: ..Any` (or `..$T`).
    pub variadic: bool,
    pub ty: Option<Expr>,
    pub default: Option<Expr>,
    /// `#deprecated`: `Some` when written after the default, holding the message string if one
    /// follows.
    pub deprecated: Option<Option<Arc<[u8]>>>,
    pub notes: Vec<Note>,
    pub span: Span,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// A return value of a procedure header, optionally named or defaulted.
pub struct Return {
    pub name: Option<Ident>,
    /// `None` for `-> x := 5` (the type comes from the default value).
    pub ty: Option<Expr>,
    pub default: Option<Expr>,
    /// `#must`
    pub must: bool,
    pub span: Span,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub enum ForeignName {
    /// `#foreign lib` — symbol is the declaration's name.
    Default,
    /// The symbol written after the library: `#foreign lib "symbol"`.
    Named(Arc<str>),
}

/// `#foreign lib "symbol"` / `#elsewhere lib "symbol"`; `library == None` for a bare `#foreign;`.
#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct Foreign {
    pub library: Option<Ident>,
    pub name: ForeignName,
}

/// How a procedure literal was written when it is a desugared lambda.
#[derive(Clone, Copy, Debug, StructEq, Default, PartialEq, Eq)]
#[struct_eq(crate::parser::Compare)]
pub enum LambdaKind {
    /// An ordinary procedure.
    #[default]
    None,
    /// `(x) => expr`: the body is `return expr;` and the result type is inferred.
    Expr,
    /// `(x) => { ... }`: a block body; results come from the expected procedure type.
    Block,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// A procedure's signature and directives: what a procedure literal and a procedure type share.
pub struct ProcHeader {
    pub id: AstId,
    pub params: Vec<Param>,
    pub returns: Vec<Return>,
    pub flags: ProcFlags,
    /// `#foreign library_name ["symbol"]`
    pub foreign: Option<Foreign>,
    /// The `#modify { ... }` blocks, which may rewrite polymorphic bindings, in the order
    /// they run.
    pub modify: Vec<Block>,
    pub notes: Vec<Note>,
    pub span: Span,
    /// `operator +` style declarations: the operator text.
    pub operator: Option<Arc<str>>,
    /// `#bake_arguments` removed parameters, so `span`'s text lists more than `params`.
    pub baked: bool,
}

impl ProcHeader {
    /// Whether calls use the C calling convention: `#c_call`, a C++ method, or a foreign import.
    #[must_use]
    pub fn uses_c_abi(&self) -> bool {
        self.flags.c_call() || self.flags.cpp_method() || self.foreign.is_some()
    }
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// A procedure literal: its header and body.
pub struct ProcLit {
    pub header: Arc<ProcHeader>,
    body: ProcBody,
}

// Aggregates

#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq)]
#[struct_eq(crate::parser::Compare)]
pub enum StructKind {
    Struct,
    Union,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct UnionTag {
    pub name: Ident,
    pub ty: Option<Box<Expr>>,
    pub value: Option<Box<Expr>>,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// A `struct` or `union` definition.
pub struct StructLit {
    pub id: AstId,
    pub kind: StructKind,
    /// Tagged union: `union tag : TagType { .A ,, a: int; }`. The tag may have a default
    /// (`union tag: TagType = .B {`, `union tag := TagType.B {`); without a written type the
    /// type is the default's.
    pub tag: Option<UnionTag>,
    /// `struct (T: Type, N := 4)`
    pub params: Vec<Param>,
    /// Body statements: declarations, `using`, `#if`, `#place`, `#as`, nested anonymous struct/union.
    pub body: Vec<Stmt>,
    pub flags: StructFlags,
    /// The `#modify { ... }` blocks, in the order they run.
    pub modify: Vec<Block>,
    pub notes: Vec<Note>,
    pub span: Span,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct EnumMember {
    pub name: Ident,
    pub value: Option<Expr>,
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub enum EnumItem {
    Member(EnumMember),
    /// `#insert` inside an enum body generating members.
    Insert(Expr),
    /// `using Other;` or `using,except(A) Other;` inside an enum body: the members of another
    /// enum, in order, minus the ones the filter drops.
    Using(Box<UsingStmt>),
    /// `#if` inside an enum body.
    If {
        cond: Expr,
        then_items: Vec<EnumItem>,
        else_items: Vec<EnumItem>,
    },
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// An `enum` or `enum_flags` definition.
pub struct EnumLit {
    pub id: AstId,
    pub flags_enum: bool,
    /// The type written after `enum`, such as `u8`.
    pub base: Option<Expr>,
    pub items: Vec<EnumItem>,
    /// Written `#specified`.
    pub specified: bool,
    /// Written `#complete`.
    pub complete: bool,
    pub notes: Vec<Note>,
    pub span: Span,
}

// Statements and declarations

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// A braced list of statements, which opens a lexical scope.
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
    /// The checks `#no_abc { ... }` / `#no_aoc { ... }`, or a loop or `if` flagged with them,
    /// turn off for this block.
    pub checks_off: CheckBits,
}

#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq)]
#[struct_eq(crate::parser::Compare)]
pub enum DeclKind {
    /// `x: T = v` / `x := v` / `x: T`
    Var,
    /// `x :: v` / `x: T : v`
    Const,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// A declaration statement: one or more names with a type and/or a value (`a, b := 1, 2;`,
/// `f :: () {}`). Fields that few declarations use are in [`DeclRare`].
pub struct Decl {
    pub id: AstId,
    pub names: Few<Ident>,
    pub kind: DeclKind,
    pub ty: Option<Expr>,
    /// `None` = default-initialize. `Some(Uninit)` = `---`.
    pub value: DeclValue,
    pub using: bool,
    /// `#as using` / `#as x: T` in struct bodies.
    pub as_: bool,
    /// `` `x := ... `` declares into the macro caller's scope.
    pub backtick: bool,
    pub notes: Notes,
    pub span: Span,
    /// The fields almost no declaration uses; see `DeclRare` and the accessors below.
    pub rare: Option<Box<DeclRare>>,
}

/// The rarely used parts of a `Decl`, boxed so an ordinary declaration does not carry them.
#[derive(Clone, Debug, StructEq, Default)]
#[struct_eq(crate::parser::Compare)]
pub struct DeclRare {
    /// Further values of `a, b := 1, 2;` (the first is in `value`).
    pub extra_values: Vec<Expr>,
    /// Mixed declare/assign lists, parallel to `names` (empty otherwise): `true` assigns to an
    /// existing variable, as in `a=, b := f();` or `a:, b = f();`.
    pub existing: Vec<bool>,
    /// Mixed lists: for an existing entry that is not a plain name (`ok:, t.str = f();`), the
    /// place assigned to; parallel to `names` (empty otherwise). Its `names` entry is the
    /// place's root variable, spanning the whole place.
    pub targets: Vec<Option<Expr>>,
    /// `using,except(x) name: T;`
    pub using_filter: Option<UsingFilter>,
    /// Per name of a list, `` a, `b := ... ``: which ones go to the caller's scope (empty = all
    /// follow `backtick`).
    pub backtick_names: Vec<bool>,
    /// `#align N`
    pub align: Option<Expr>,
    /// `#elsewhere` / `#no_reset` / other trailing flags, kept by name.
    pub flags: Vec<Ident>,
    /// `#deprecated "message"`: the message, when the flag has one.
    pub deprecated_message: Option<Arc<[u8]>>,
    /// `x: T #elsewhere lib ["symbol"]`: the library (and symbol) providing the variable.
    pub foreign: Option<Foreign>,
    /// `.TAG ,, member: T;` in a tagged union body: the tag value selecting this member
    /// (an enum member, an integer such as `-12`, or a type such as `u16`).
    pub union_tag: Option<Expr>,
}

impl DeclRare {
    fn is_empty(&self) -> bool {
        self.extra_values.is_empty()
            && self.existing.is_empty()
            && self.targets.is_empty()
            && self.using_filter.is_none()
            && self.backtick_names.is_empty()
            && self.align.is_none()
            && self.flags.is_empty()
            && self.deprecated_message.is_none()
            && self.foreign.is_none()
            && self.union_tag.is_none()
    }
}

impl Decl {
    /// Sets the rare fields; `None` is stored when they are all empty.
    pub fn set_rare(&mut self, rare: DeclRare) {
        self.rare = if rare.is_empty() {
            None
        } else {
            Some(Box::new(rare))
        };
    }

    /// Drops the rare box when every field in it is empty.
    pub fn trim_rare(&mut self) {
        if self.rare.as_ref().is_some_and(|r| r.is_empty()) {
            self.rare = None;
        }
    }

    /// The rare fields for in-place edits (created empty on first use).
    pub fn rare_mut(&mut self) -> &mut DeclRare {
        self.rare.get_or_insert_with(Default::default)
    }

    /// [`DeclRare::extra_values`], empty when there are none.
    pub fn extra_values(&self) -> &[Expr] {
        self.rare.as_ref().map_or(&[], |r| &r.extra_values)
    }

    /// [`DeclRare::existing`], empty when there are none.
    pub fn existing(&self) -> &[bool] {
        self.rare.as_ref().map_or(&[], |r| &r.existing)
    }

    /// [`DeclRare::targets`], empty when there are none.
    pub fn targets(&self) -> &[Option<Expr>] {
        self.rare.as_ref().map_or(&[], |r| &r.targets)
    }

    /// [`DeclRare::using_filter`].
    pub fn using_filter(&self) -> Option<&UsingFilter> {
        self.rare.as_ref().and_then(|r| r.using_filter.as_ref())
    }

    /// [`DeclRare::backtick_names`], empty when there are none.
    pub fn backtick_names(&self) -> &[bool] {
        self.rare.as_ref().map_or(&[], |r| &r.backtick_names)
    }

    /// [`DeclRare::align`].
    pub fn align(&self) -> Option<&Expr> {
        self.rare.as_ref().and_then(|r| r.align.as_ref())
    }

    /// [`DeclRare::flags`], empty when there are none.
    pub fn flags(&self) -> &[Ident] {
        self.rare.as_ref().map_or(&[], |r| &r.flags)
    }

    /// `#deprecated` after the declaration: `Some` when written, holding the message if one
    /// follows.
    pub fn deprecated_flag(&self) -> Option<Option<&[u8]>> {
        let rare = self.rare.as_ref()?;

        let deprecated = rare.flags.iter().any(|f| f.name.as_str() == "deprecated");

        deprecated.then_some(rare.deprecated_message.as_deref())
    }

    /// [`DeclRare::foreign`].
    pub fn foreign(&self) -> Option<&Foreign> {
        self.rare.as_ref().and_then(|r| r.foreign.as_ref())
    }

    /// [`DeclRare::union_tag`].
    pub fn union_tag(&self) -> Option<&Expr> {
        self.rare.as_ref().and_then(|r| r.union_tag.as_ref())
    }
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// One `case` of a `switch` or `#if` switch.
pub struct Case {
    /// Empty = default case (`case;`).
    pub values: Vec<Expr>,
    pub body: Vec<Stmt>,
    /// Body ends in `#through;`
    pub through: bool,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq)]
#[struct_eq(crate::parser::Compare)]
pub enum AssignOp {
    Assign,
    /// A compound assignment: `x += y` is `Op(BinOp::Add)`.
    Op(BinOp),
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// A `for` loop over a range or a collection, with its iteration modifiers.
pub struct For {
    /// `for x, i: range` names (iterator and index).
    pub it: Option<Ident>,
    pub index: Option<Ident>,
    /// `for *x: ...` iterates by pointer.
    pub by_pointer: bool,
    /// `for < ...` iterates in reverse.
    pub reverse: bool,
    /// ``for *=cond ...``: iterate by pointer when `cond` holds.
    pub pointer_if: Option<Expr>,
    /// ``for <=cond ...``: iterate in reverse when `cond` holds.
    pub reverse_if: Option<Expr>,
    /// `for: path ...` custom iterator modifier: a name or a `.`-chain of names.
    pub iterator: Option<Expr>,
    /// Which of the iterator and index names were written with a backtick
    /// (``for value, `it_index: ...``). Those are also declared in the macro caller's scope.
    pub backticks: [bool; 2],
    /// `for a..b` (range) or `for collection`.
    pub over: ForOver,
    pub body: Box<Stmt>,
    pub flags: Vec<Ident>,
}

impl For {
    /// Where the loop writes its iterator and index names.
    pub fn name_spans(&self) -> [Option<Span>; 2] {
        [self.it.map(|i| i.span), self.index.map(|i| i.span)]
    }

    /// Whether either loop name is declared in the macro caller's scope.
    pub fn declares_in_caller(&self) -> bool {
        self.backticks.contains(&true)
    }
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub enum ForOver {
    Range(Expr, Expr),
    Collection(Expr),
}

#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq)]
#[struct_eq(crate::parser::Compare)]
/// The visibility set by `#scope_file`, `#scope_export` or `#scope_module`.
pub enum ScopeKind {
    File,
    Export,
    Module,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub enum ImportSource {
    /// `#import "Basic"`
    Module(Arc<str>),
    /// `#import,file "x.jai"`
    File(Arc<str>),
    /// `#import,dir "path"`
    Dir(Arc<str>),
    /// `#import,string "source"`
    String(Arc<str>),
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// An `#import` in any of its forms, with its argument lists and the name it binds.
pub struct Import {
    pub source: ImportSource,
    /// `#import "X"(PARAM=1)`
    pub params: Vec<Arg>,
    /// The first argument list was written, even when empty.
    pub module_params_present: bool,
    /// Start of the second (PROGRAM) argument list in `params`, if written.
    pub program_params_start: Option<usize>,
    /// `Name :: #import "X"` binds a namespace instead of importing names.
    pub name: Option<Ident>,
    /// `using,only(...)` / `#import,except` style flags, kept raw.
    pub flags: Vec<Ident>,
    /// `using,except(x) Name :: #import "X";`
    pub using: Option<UsingFilter>,
    pub span: Span,
}

/// Prefix of the hidden name an `#import` written inside an expression is declared under.
pub const EXPRESSION_IMPORT_PREFIX: &str = "__import_expr_";

impl Import {
    /// The import was written inside an expression (`(#import "Basic").print(...)`), so its
    /// statement is the hoisted declaration, not text of its own in the file.
    pub fn is_expression(&self) -> bool {
        self.name
            .is_some_and(|n| n.name.as_str().starts_with(EXPRESSION_IMPORT_PREFIX))
    }
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub enum UsingFilter {
    None,
    Only(Vec<Ident>),
    Except(Vec<Ident>),
    /// The `a = b` pairs of `using,map(...)`, as `(a, b)` in the order written.
    Map(Vec<(Ident, Ident)>),
    /// A filter given as an expression: `using,only(.["+", "-"]) Basic;`, `using,except NAMES x: T;`.
    Computed {
        kind: UsingFilterKind,
        expr: Expr,
    },
}

#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq)]
#[struct_eq(crate::parser::Compare)]
pub enum UsingFilterKind {
    Only,
    Except,
    Map,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// What a statement is.
pub enum StmtKind {
    Decl(Arc<Decl>),
    Expr(Expr),
    Assign {
        op: AssignOp,
        lhs: Vec<Expr>,
        rhs: Vec<Expr>,
    },
    Block(Block),
    If {
        cond: Box<Expr>,
        then_branch: Box<Stmt>,
        else_branch: Option<Box<Stmt>>,
    },
    /// `if x == { case ...; }`
    Switch(Box<SwitchStmt>),
    /// `#if x == { case ...; }`: only the matching case's statements are compiled.
    StaticSwitch(Box<SwitchStmt>),
    While(Box<WhileStmt>),
    For(Box<For>),
    Break(Option<Ident>),
    Continue(Option<Ident>),
    /// `remove;` / `remove it;` in for loops.
    Remove(Option<Ident>),
    Return {
        values: Vec<Arg>,
        backtick: bool,
        /// `return,macro_constant`: the value is a compile-time constant of the macro call.
        macro_constant: bool,
    },
    Defer {
        body: Box<Stmt>,
        backtick: bool,
        /// `defer,scope(s)`: the `Scope` whose end runs the statement.
        scope: Option<Box<Expr>>,
    },
    /// `using expr;` (filters: `using,only(a,b) x;`)
    Using(Box<UsingStmt>),
    PushContext(Box<PushContextStmt>),
    /// `#if cond { } else { }`, also at file and struct scope.
    StaticIf(Box<StaticIfStmt>),
    /// `#insert expr;` (flags e.g. `,scope(x)`).
    Insert(Box<InsertStmt>),
    /// `#assert cond "message";`, or `#assert(cond, "format %", args)`.
    Assert(Arc<AssertStmt>),
    /// Top-level `#run expr;`
    Run(Box<Expr>),
    Import(Arc<Import>),
    /// `#load "file.jai";`
    Load {
        path: Arc<str>,
        span: Span,
    },
    Scope(ScopeKind),
    /// `#add_context name: T = v;`
    AddContext(Arc<Decl>),
    /// `#module_parameters (A := 1) (B := 2);` second list = parameters visible to importers' runtime.
    ModuleParameters(Box<ModuleParametersStmt>),
    /// `#placeholder name;`
    Placeholder(Vec<Ident>),
    /// `#place field;` inside struct bodies.
    Place(Box<Expr>),
    /// `#overlay(field)` prefix on the following struct member declaration.
    Overlay(Box<Expr>),
    /// `#through;` (normally folded into `Case::through`).
    Through,
    /// `#program_export`-style top-level directives we keep for completeness.
    Directive(Box<DirectiveStmt>),
    /// `push_context,defer_pop ctx;`: push now, pop at the end of the scope.
    PushContextDefer(Box<PushContextDeferStmt>),
    /// `#scope_bind(s)(a, b);`: makes the named declarations visible in the `Scope` `s`.
    ScopeBind(Box<ScopeBindStmt>),
    /// Empty statement (`;`).
    Empty,
    /// A lone `case x; ...` as the body of `#code case ...` (yield-jai builds switches
    /// from them); not valid as a statement.
    Case(Arc<Case>),
}

// The payloads below are boxed in `StmtKind` because they are rare and large: every `Stmt` pays
// for its biggest inline variant, and the tree of every compile stays alive in the language server.

/// A `switch` (`if x == { ... }`) or a `#if x == { ... }`; `complete` is always false for the latter.
#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct SwitchStmt {
    pub value: Expr,
    pub cases: Vec<Case>,
    pub complete: bool,
    /// `if #complete x == {`: from the `if` through the opening brace.
    pub header: Span,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// A `while` loop.
pub struct WhileStmt {
    /// The loop's name for `break name`, written before the loop or as `name := cond`.
    pub label: Option<Ident>,
    /// `while name := cond`: `name` also holds the condition's value inside the loop.
    pub bind_label: bool,
    /// A backtick condition binding is also visible in an expansion's caller scope.
    pub backtick_label: bool,
    pub cond: Expr,
    pub body: Box<Stmt>,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct UsingStmt {
    pub value: Expr,
    pub filter: UsingFilter,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct PushContextStmt {
    pub backtick: bool,
    pub context: Expr,
    pub body: Box<Stmt>,
    /// No context was named (`push_context { }`): `context` is the current one, and a copy
    /// of it is pushed (a default one where there is none).
    pub bare: bool,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct PushContextDeferStmt {
    pub context: Expr,
    /// `push_context,defer_pop;`: as `PushContextStmt::bare`.
    pub bare: bool,
    /// A macro backtick gives the restoration lifetime to the caller's scope.
    pub backtick: bool,
    /// `push_context,defer_pop(s) ctx;`: the `Scope` whose end restores the context.
    pub scope: Option<Expr>,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct ScopeBindStmt {
    pub scope: Expr,
    pub names: Vec<Ident>,
}

/// The `#scope_*` directives that name a scope.
#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub enum ScopeValue {
    /// `#scope_caller`: a macro parameter's default, the scope of the macro's call.
    Caller,
    /// `#scope_current`: the scope the directive is written in.
    Current,
    /// `#scope_ident(x)`: the scope that declares `x`, searching outward.
    Ident(Ident),
    /// `#scope_parent(x)`: the scope enclosing a `Scope`, or the scope a `Code` was written in.
    Parent(Box<Expr>),
    /// `#scope_make(parent)`: a new empty scope inside `parent`.
    Make(Box<Expr>),
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// A statement-level `#if`, whose branches are lists of statements.
pub struct StaticIfStmt {
    pub cond: Expr,
    pub then_branch: Vec<Stmt>,
    pub else_branch: Vec<Stmt>,
    /// From `#if` (or the `else` of an `else #if` chain) to the end of the then branch.
    pub then_arm: Span,
    /// From `else` to the end of the statement, when there is an else branch.
    pub else_arm: Option<Span>,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct InsertStmt {
    pub value: Expr,
    pub flags: Vec<Ident>,
    pub scope: Option<Expr>,
    pub replacements: Vec<Arg>,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct ModuleParametersStmt {
    pub params: Vec<Param>,
    /// The second list: the parameters visible to importers' runtime.
    pub runtime_params: Vec<Param>,
    pub body: Option<Block>,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct DirectiveStmt {
    pub name: Ident,
    pub kind: DirectiveKind,
    pub flags: Vec<Ident>,
    pub args: Vec<Expr>,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
/// A statement, with the `@note`s written after it.
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
    pub notes: Notes,
}

/// A parsed file.
#[derive(Clone, Debug)]
pub struct File {
    pub file: crate::source::FileId,
    pub stmts: Vec<Stmt>,
    /// The constructs the parser reads although `jaic` rejects them, for the compiler to report
    /// where the file is the program's own.
    pub lenient: Vec<ParsedLeniency>,
}

/// A [`crate::diagnostics::Code`] the parser found, and where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedLeniency {
    pub kind: crate::diagnostics::Code,
    pub span: Span,
}

#[cfg(test)]
mod tests {
    use std::mem::size_of;

    use super::*;

    /// The language server keeps the syntax tree of every file of a compile alive, so the size of
    /// these nodes is a memory budget (a 132k-line project has about a million of them). Rare or
    /// large payloads belong behind a `Box` (see `InsertStmt`, `DeclRare`), not inline. If a change
    /// pushes a node over its bound, box the new field instead of raising the bound.
    #[test]
    fn node_sizes_stay_small() {
        assert!(
            size_of::<Expr>() <= 56,
            "Expr is {} bytes",
            size_of::<Expr>()
        );
        assert!(
            size_of::<Stmt>() <= 88,
            "Stmt is {} bytes",
            size_of::<Stmt>()
        );
        assert!(
            size_of::<Decl>() <= 176,
            "Decl is {} bytes",
            size_of::<Decl>()
        );
        assert!(size_of::<Arg>() <= 88, "Arg is {} bytes", size_of::<Arg>());
    }

    #[test]
    fn int128_round_trips() {
        for v in [0, 1, u64::MAX as u128, 1 << 64, u128::MAX] {
            assert_eq!(Int128::new(v).get(), v);
        }
    }
}
