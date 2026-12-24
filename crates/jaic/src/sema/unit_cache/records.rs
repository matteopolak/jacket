//! What a unit's artifact holds: records of symbolic ids and plain data
//! (module cache (`crates/jaic/src/sema/unit_cache/mod.rs`)).
//!
//! Nothing here may hold a dense id of the process that made it (a type, entity, scope,
//! procedure or file number, or a `Value`, which embeds them): a record is shared between
//! compilers whose numbers differ. A test (`records_hold_no_dense_ids`) reads this file and
//! fails if one of those types is named in it.

/// A unit by what identifies it: the entry path (below the stdlib root for stdlib units) and
/// the parameters as written.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UnitRef {
    pub path: String,
    pub params: Vec<(String, SymValue)>,
}

/// An entity of a unit by name, not by number: the chain of declared names (`Table.Entry`).
/// `ordinal` orders the entities of one name in one scope by declaration, so each overload has
/// an identity of its own.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntityRef {
    pub unit: UnitRef,
    pub path: Vec<String>,
    pub ordinal: u32,
}

/// A byte range of one of the unit's files, by position in the unit's file list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SpanRecord {
    pub file: u32,
    pub start: u32,
    pub end: u32,
}

/// A type by shape (structural) or by declaration (nominal).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TypeRef {
    Void,
    Bool,
    Int {
        bits: u8,
        signed: bool,
    },
    Float {
        bits: u8,
    },
    WideFloat(WideFloatKind),
    WideInt {
        signed: bool,
    },
    String,
    Type,
    Any,
    Code,
    Scope,
    Null,
    CompileTimeOnly,
    PolyParam,
    Pointer(Box<TypeRef>),
    Array {
        elem: Box<TypeRef>,
        kind: ArrayShape,
    },
    Proc(Box<ProcShape>),
    /// A struct, enum or distinct type: its declaring entity, and for an instance of a
    /// polymorphic struct the arguments.
    Nominal {
        entity: EntityRef,
        args: Vec<SymValue>,
    },
    /// The program's `Context`, which every unit that adds to it shapes: it is the one of the
    /// compile that imports.
    Context,
    /// A polymorphic struct before it is given arguments.
    PolyStruct {
        entity: EntityRef,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WideFloatKind {
    X87,
    Binary128,
    Binary16,
    LongBinary128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArrayShape {
    Fixed(u64),
    View,
    Resizable,
}

/// The type of a procedure, as far as type identity goes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProcShape {
    pub params: Vec<TypeRef>,
    pub returns: Vec<TypeRef>,
    pub variadic: Option<u32>,
    pub c_varargs: bool,
    pub c_call: bool,
    pub no_context: bool,
    pub non_pod_return: bool,
    pub cpp_method: bool,
}

/// A compile-time value in symbolic form. A `Code` or `Scope` value, and an aggregate with a
/// pointer into something the unit does not own, cannot be written: the unit is then marked
/// `unserializable`.
#[derive(Clone, Debug, PartialEq)]
pub enum SymValue {
    Int(i128),
    /// The bits of the float and the three flags of how its literal converts.
    Float(u64, FloatFlags),
    Bool(bool),
    String(Vec<u8>),
    Type(TypeRef),
    Null,
    Proc(EntityRef),
    Bytes(Vec<u8>),
    /// The bytes of an aggregate and the pointers inside it, each as what it points at.
    Pointers(Vec<u8>, Vec<SymReloc>),
    Void,
    /// An integer or enum member of the named type: a module parameter that is one.
    Constant(TypeRef, i128),
    /// A member of an enum written in the module's own parameters, which is no declaration of
    /// the unit: which enum it is, is the module's.
    Anonymous(i128),
}

/// A pointer inside a constant: `offset` bytes in, to `target` plus `addend`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SymReloc {
    pub offset: u64,
    pub target: SymTarget,
    pub addend: i64,
}

/// What a pointer in a constant points at, without the compiler's numbering of globals and
/// procedures.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SymTarget {
    /// The descriptor `type_info` gives this type.
    TypeInfo(TypeRef),
    /// The code of this procedure.
    Proc(EntityRef),
    /// The read-only bytes of a string literal.
    String(Vec<u8>),
    /// The data of an array literal that no name holds: its bytes and what they point at.
    Data {
        bytes: Vec<u8>,
        align: u64,
        relocs: Vec<SymReloc>,
    },
}

impl Eq for SymValue {
}

impl std::hash::Hash for SymValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);

        match self {
            SymValue::Int(v) => v.hash(state),
            SymValue::Float(bits, flags) => (bits, flags).hash(state),
            SymValue::Bool(v) => v.hash(state),
            SymValue::String(v) | SymValue::Bytes(v) => v.hash(state),
            SymValue::Type(t) => t.hash(state),
            SymValue::Constant(t, v) => (t, v).hash(state),
            SymValue::Anonymous(v) => v.hash(state),
            SymValue::Proc(e) => e.hash(state),
            SymValue::Pointers(b, r) => (b, r).hash(state),
            SymValue::Null | SymValue::Void => {}
        }
    }
}

/// What a float literal's precision says (`FloatLiteralPrecision`): it defaults to `float64`,
/// it must stay `float64`, and it must because of its digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FloatFlags {
    pub defaults_to_float64: bool,
    pub requires_float64: bool,
    pub requires_float64_for_digits: bool,
}

/// A diagnostic with positions as (file index, offset).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticRecord {
    pub code: String,
    pub warning: bool,
    pub message: String,
    pub span: Option<SpanRecord>,
    pub label: Option<String>,
    pub notes: Vec<(Option<SpanRecord>, String)>,
    pub help: Vec<String>,
}

/// The parameter of a procedure signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamRecord {
    pub name: Option<String>,
    pub ty: TypeRef,
    /// The default as a source range, parsed again when a call needs it.
    pub default: Option<SpanRecord>,
    pub variadic: bool,
    pub using: bool,
    pub discard: bool,
    pub span: Option<SpanRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureRecord {
    pub params: Vec<ParamRecord>,
    pub returns: Vec<TypeRef>,
    pub return_names: Vec<Option<String>>,
    pub ty: TypeRef,
    pub has_context: bool,
    pub c_call: bool,
    pub c_varargs: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldRecord {
    pub name: Option<String>,
    pub ty: TypeRef,
    pub offset: u64,
    pub align: u64,
    pub using: bool,
    pub as_: bool,
    pub overlay: bool,
    pub placed: bool,
    /// The text of each note with where it is written.
    pub notes: Vec<(String, Option<SpanRecord>)>,
    pub span: Option<SpanRecord>,
}

/// A declared type with its layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeRecord {
    Struct {
        is_union: bool,
        fields: Vec<FieldRecord>,
        size: u64,
        align: u64,
        span: Option<SpanRecord>,
    },
    Enum {
        base: TypeRef,
        members: Vec<(String, i128)>,
        is_flags: bool,
        specified: bool,
        complete: bool,
        span: Option<SpanRecord>,
    },
    Distinct {
        base: TypeRef,
        isa: bool,
        from: Vec<TypeRef>,
    },
}

/// What a resolved entity names.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Const {
        value: SymValue,
        ty: TypeRef,
    },
    Proc(SignatureRecord),
    /// An alias of an overload set.
    ProcSet(Vec<EntityRef>),
    Global {
        ty: TypeRef,
        init: Vec<u8>,
        /// The pointers inside `init`.
        relocs: Vec<SymReloc>,
    },
    Type(TypeRecord),
    /// A polymorphic procedure, macro or struct: resolved from its source on use. Nothing of
    /// its syntax is stored, only where it is written.
    Template(TemplateShape),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TemplateKind {
    Proc,
    Macro,
    Struct,
}

/// Where a template is written, so it can be parsed again when something uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemplateShape {
    pub kind: TemplateKind,
    pub declaration: SpanRecord,
}

/// How an entity was resolved when the unit was exported.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Resolved(Answer),
    /// Resolving it failed; an importer that uses it gets this error.
    Failed(DiagnosticRecord),
    /// The answer is not written (a module alias, a library, a foreign declaration): the entity
    /// resolves from its syntax when something asks, as it would for an uncached unit.
    Unrecorded,
}

/// One declared name of the unit.
#[derive(Clone, Debug, PartialEq)]
pub struct EntityRecord {
    pub name: String,
    /// Where it is declared: the module scope, or the scope of one of the unit's files
    /// (by position in the file list).
    pub scope: ScopeSlot,
    pub exported: bool,
    pub file_private: bool,
    /// Position in declaration order among the entities of the scope (not the compiler's own
    /// `order`, which counts every entity made before).
    pub order: u32,
    pub ordinal: u32,
    pub span: Option<SpanRecord>,
    /// The whole statement that declares it, with the `;` that ends it, and the entity's
    /// position among the names that statement declares. `None` for an entity the declaration
    /// of another makes (the members of a `using` enum).
    pub declaration: Option<SpanRecord>,
    pub index: u32,
    /// Declared without a type as an untyped literal (`X :: 5`).
    pub untyped_const: bool,
    /// The untyped constant has a type of its own (`X :: #run -> u32 {...}`).
    pub own_type: bool,
    pub complement: bool,
    pub written: Option<i128>,
    pub outcome: Outcome,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScopeSlot {
    Module,
    File(u32),
}

/// One source file of the unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRecord {
    /// Below the unit's entry folder, with `/` separators.
    pub path: String,
    /// The file's top-level statements in order, each by the range to parse it again from.
    pub statements: Vec<StatementRecord>,
}

/// One top-level statement of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatementRecord {
    /// The statement with the `;` that ends it.
    pub range: SpanRecord,
    pub kind: StatementKind,
    /// How many platform `#if` branches the statement was inside, which the parse of it
    /// again is told (the branch itself is not recorded: only the one taken is read).
    pub nested: u16,
    /// What the statement can be made from again without reading it, when it is a plain
    /// constant whose value nothing needs until a name is looked up, a `using` enum or a
    /// foreign variable.
    pub stub: Option<crate::parser::StubShape>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatementKind {
    /// A declaration: its entities are in the unit's entity records.
    Declaration,
    /// Any other statement (`#import`, `#if`, `#run`, `#assert`, `#module_parameters`, ...):
    /// declared again from its range, with whatever it does.
    Directive,
    /// `#load`: the file at this position in the unit's file list is declared here.
    Load(u32),
    /// An `#assert`: it held when the unit was made, so declaring the unit again skips it.
    Checked,
    /// `#scope_file`, `#scope_export` or `#scope_module`: the visibility of what follows.
    Scope(ScopeStatement),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeStatement {
    File,
    Export,
    Module,
}

/// Everything importers can reach in a unit, with no process-specific number in it.
#[derive(Clone, Debug, PartialEq)]
pub struct UnitRecords {
    pub unit: UnitRef,
    pub files: Vec<FileRecord>,
    pub entities: Vec<EntityRecord>,
    /// Types declared inside other types (`Table.Entry`), by entity path.
    pub nested_types: Vec<(Vec<String>, TypeRecord)>,
}

#[cfg(test)]
mod tests {
    /// The record types hold no dense id of a compiler: a type named here would make a record
    /// depend on the numbering of the process that wrote it. This reads the code above and
    /// fails when the name of one appears outside a comment.
    #[test]
    fn records_hold_no_dense_ids() {
        const FORBIDDEN: [&str; 10] = [
            "TypeId", "EntityId", "ScopeId", "ProcId", "FileId", "Value", "ModuleId", "CodeId",
            "FuncId", "GlobalId",
        ];

        let source = include_str!("records.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();

        for (number, line) in code.lines().enumerate() {
            let line = line.split("//").next().unwrap();

            for word in line.split(|c: char| !c.is_alphanumeric() && c != '_') {
                assert!(
                    !FORBIDDEN.contains(&word),
                    "records.rs:{}: `{word}` is a dense id of one compiler",
                    number + 1
                );
            }
        }
    }
}
