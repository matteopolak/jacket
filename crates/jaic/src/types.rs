//! Type table. Structural types are interned; structs, enums and distinct
//! types are nominal and carry their own info records, filled in lazily by sema.
use std::sync::Arc;

use crate::ast::AstId;
use crate::fxhash::HashMap;
use crate::intern::Sym;
use crate::layout::{BuiltinLayouts, DataLayout};
use crate::source::Span;

/// Identifies an interned type in `Types`; equal types have equal ids.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct TypeId(pub u32);

/// How an array's length is held.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub enum ArrayKind {
    /// Element count.
    Fixed(u64),
    View,
    Resizable,
}

/// The signature of a procedure type, as far as type identity goes.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProcType {
    pub params: Vec<TypeId>,
    pub returns: Vec<TypeId>,
    /// The position of the Jai variadic parameter (`..T`, received as `[] T`), if any: a
    /// parameter after it takes its default.
    pub variadic: Option<usize>,
    /// C-style varargs (`..` with `#c_call`/`#foreign`).
    pub c_varargs: bool,
    pub c_call: bool,
    pub no_context: bool,
    /// `#cpp_return_type_is_non_pod`: a struct result is returned through a hidden
    /// result pointer even when the C ABI would return it in registers.
    pub non_pod_return: bool,
    /// `#cpp_method`: a C++ member function, whose first parameter is the object. The
    /// Microsoft C++ ABI returns its struct results through a pointer passed after it.
    pub cpp_method: bool,
}

/// The shape of a type, which `Types` interns to a `TypeId`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum TypeKind {
    Void,
    Bool,
    Int {
        bits: u8,
        signed: bool,
    },
    Float {
        bits: u8,
    },
    /// A float wider than `float64`: `float128` (IEEE binary128), or C's x87 `long double`
    /// (`#jaic_type long_double`, see `crates/jaic/src/abi.rs`). Its values live in
    /// 16 bytes of memory, like a small struct.
    WideFloat(crate::wide_float::WideFloat),
    /// `s128` or `u128`. Like a wide float, its values live in 16 bytes of memory and every
    /// operation on them is an `ir::Intrinsic::WideInt`.
    WideInt {
        signed: bool,
    },
    String,
    /// The type of types (`Type`).
    Type,
    Any,
    Code,
    /// A scope of the program being compiled (`Scope`, from `#scope_caller`). Its values exist
    /// only while a macro is expanded, so it has no size and no runtime form.
    Scope,
    Pointer(TypeId),
    Array {
        elem: TypeId,
        kind: ArrayKind,
    },
    Proc(Arc<ProcType>),
    Struct(StructId),
    Enum(EnumId),
    Distinct(DistinctId),
    /// The type of `null` before it meets a pointer/proc type.
    Null,
    /// Overload sets, modules and other compile-time-only entities.
    CompileTimeOnly,
    /// A polymorphic parameter or result inside the type of a polymorphic procedure
    /// (`type_of(proc)`); it prints as `$`.
    PolyParam,
    /// A polymorphic struct before it is given arguments (`type_of(Table)` is `Type`, and
    /// the template itself is a `Type` value naming it).
    PolyStruct {
        id: crate::sema::value::PolyStructId,
        name: Sym,
    },
}

/// The kinds that name themselves: what a stored reference to a type holds when the type is not
/// a pointer, an array or one declared by name. The others are not written and are not read.
impl jaic_codec::Encode for TypeKind {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            TypeKind::Void => out.push(0),
            TypeKind::Bool => out.push(1),
            TypeKind::Int {
                bits,
                signed,
            } => {
                out.push(2);
                bits.encode(out);
                signed.encode(out);
            }
            TypeKind::Float {
                bits,
            } => {
                out.push(3);
                bits.encode(out);
            }
            TypeKind::WideFloat(w) => {
                out.push(4);
                w.encode(out);
            }
            TypeKind::WideInt {
                signed,
            } => {
                out.push(5);
                signed.encode(out);
            }
            TypeKind::String => out.push(6),
            TypeKind::Type => out.push(7),
            TypeKind::Any => out.push(8),
            TypeKind::Code => out.push(9),
            TypeKind::Scope => out.push(10),
            TypeKind::Null => out.push(11),
            TypeKind::CompileTimeOnly => out.push(12),
            TypeKind::PolyParam => out.push(13),
            _ => out.push(255),
        }
    }
}

impl jaic_codec::Decode for TypeKind {
    fn decode(input: &mut jaic_codec::Reader<'_>) -> Option<Self> {
        Some(match u8::decode(input)? {
            0 => TypeKind::Void,
            1 => TypeKind::Bool,
            2 => TypeKind::Int {
                bits: u8::decode(input)?,
                signed: bool::decode(input)?,
            },
            3 => TypeKind::Float {
                bits: u8::decode(input)?,
            },
            4 => TypeKind::WideFloat(jaic_codec::Decode::decode(input)?),
            5 => TypeKind::WideInt {
                signed: bool::decode(input)?,
            },
            6 => TypeKind::String,
            7 => TypeKind::Type,
            8 => TypeKind::Any,
            9 => TypeKind::Code,
            10 => TypeKind::Scope,
            11 => TypeKind::Null,
            12 => TypeKind::CompileTimeOnly,
            13 => TypeKind::PolyParam,
            _ => return None,
        })
    }
}

/// Index into `Types::structs`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct StructId(pub u32);

/// Index into `Types::enums`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct EnumId(pub u32);

/// Index into `Types::distincts`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct DistinctId(pub u32);

/// A member of a struct, laid out.
#[derive(Clone, Debug)]
pub struct Field {
    pub name: Option<Sym>,
    pub ty: TypeId,
    /// Byte offset in the struct.
    pub offset: u64,
    /// Alignment the layout used: the type's, or the member's `#align`.
    pub align: u64,
    pub using: bool,
    pub as_: bool,
    /// Declared after `#overlay(f)`: shares another field's storage.
    pub overlay: bool,
    /// Declared after `#place`: stored over another field, so a positional literal gives it no value.
    pub placed: bool,
    /// The member's notes with where each is written (a note's place lets an editor compile
    /// watch which compile-time code reads it through type info).
    pub notes: Vec<crate::ast::Note>,
    /// Where the member is declared.
    pub span: Span,
}

impl Field {
    /// Whether a positional struct literal gives this member a value: not when it shares another
    /// member's storage or holds nothing.
    pub fn takes_literal_value(&self) -> bool {
        !self.overlay && !self.placed && self.ty != TypeId::VOID
    }
}

/// How far laying out a struct has got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutState {
    Pending,
    InProgress,
    Done,
}

/// A struct or union, its members and its layout.
#[derive(Clone, Debug)]
pub struct StructInfo {
    pub name: Sym,
    pub ast: Option<AstId>,
    pub is_union: bool,
    /// Shared, so a caller can hold the fields while it changes other types.
    pub fields: std::sync::Arc<[Field]>,
    pub size: u64,
    pub align: u64,
    /// Some member may be at an address that is not a multiple of its alignment.
    pub under_aligned_members: bool,
    pub layout: LayoutState,
    /// Polymorphic struct this was instantiated from, with its argument values (rendered).
    pub poly_parent: Option<StructId>,
    /// Shared: reading a type's name and span must not copy its arguments.
    pub poly_args: std::sync::Arc<[crate::sema::value::Value]>,
    /// The struct whose body declares this one: `Table` for its `Entry`.
    pub owner: Option<TypeId>,
    pub span: Span,
}

/// An enum, its members and how it converts.
#[derive(Clone, Debug)]
pub struct EnumInfo {
    pub name: Sym,
    pub base: TypeId,
    /// Shared, like a struct's fields: a caller can hold the members while it changes other types.
    pub members: std::sync::Arc<[(Sym, i128)]>,
    pub is_flags: bool,
    /// `#specified` / `#complete` on the declaration; with `is_flags` they make up
    /// `Type_Info_Enum.enum_type_flags`.
    pub specified: bool,
    pub complete: bool,
    /// For `E.loose`: the strict enum type it mirrors. Loose enums convert implicitly to and
    /// from integers.
    pub loose_of: Option<TypeId>,
    pub span: Span,
}

impl EnumInfo {
    /// `Enum_Type_Flags` bits: FLAGS 0x1, COMPLETE 0x2, SPECIFIED 0x4.
    pub fn type_flags(&self) -> i64 {
        (self.is_flags as i64) | ((self.complete as i64) << 1) | ((self.specified as i64) << 2)
    }
}

/// A `#type,distinct` type over `base`.
#[derive(Clone, Debug)]
pub struct DistinctInfo {
    pub name: Sym,
    pub base: TypeId,
    /// `#type,isa` converts implicitly to its base.
    pub isa: bool,
    /// `#from(...)`: types whose values it takes as its own bits.
    pub from: Vec<TypeId>,
}

/// The interned types of one compilation and the structs, enums and distinct types they refer to.
pub struct Types {
    kinds: Vec<TypeKind>,
    intern: HashMap<TypeKind, TypeId>,
    pub structs: Vec<StructInfo>,
    pub enums: Vec<EnumInfo>,
    pub distincts: Vec<DistinctInfo>,
    /// How the target lays out data; every size and alignment here follows it.
    layout: DataLayout,
    builtins: BuiltinLayouts,
    /// `JAIC_TYPE_SCRAMBLE`: the seed that spaces the ids of new types apart with unreachable ones.
    scramble: Option<u64>,
    /// How many unreachable types the scramble made, so each is distinct.
    unreachable: u64,
    /// The names of procedures passed as struct polymorph arguments, so a type's name spells
    /// `Trait(Thing, thing_get)` rather than an id that changes between runs.
    pub proc_names: HashMap<crate::sema::value::ProcId, Sym>,
}

macro_rules! builtin {
    ($($name:ident = $idx:expr => $kind:expr),* $(,)?) => {
        impl TypeId { $(pub const $name: TypeId = TypeId($idx);)* }
        fn builtin_kinds() -> Vec<TypeKind> { vec![$($kind),*] }
    };
}

builtin! {
    VOID = 0 => TypeKind::Void,
    BOOL = 1 => TypeKind::Bool,
    S8 = 2 => TypeKind::Int { bits: 8, signed: true },
    S16 = 3 => TypeKind::Int { bits: 16, signed: true },
    S32 = 4 => TypeKind::Int { bits: 32, signed: true },
    S64 = 5 => TypeKind::Int { bits: 64, signed: true },
    U8 = 6 => TypeKind::Int { bits: 8, signed: false },
    U16 = 7 => TypeKind::Int { bits: 16, signed: false },
    U32 = 8 => TypeKind::Int { bits: 32, signed: false },
    U64 = 9 => TypeKind::Int { bits: 64, signed: false },
    F32 = 10 => TypeKind::Float { bits: 32 },
    F64 = 11 => TypeKind::Float { bits: 64 },
    STRING = 12 => TypeKind::String,
    TYPE = 13 => TypeKind::Type,
    ANY = 14 => TypeKind::Any,
    CODE = 15 => TypeKind::Code,
    NULL = 16 => TypeKind::Null,
    COMPILE_TIME = 17 => TypeKind::CompileTimeOnly,
    VOID_PTR = 18 => TypeKind::Pointer(TypeId(0)),
    U8_PTR = 19 => TypeKind::Pointer(TypeId(6)),
    POLY_PARAM = 20 => TypeKind::PolyParam,
    S128 = 21 => TypeKind::WideInt { signed: true },
    U128 = 22 => TypeKind::WideInt { signed: false },
    F128 = 23 => TypeKind::WideFloat(crate::wide_float::WideFloat::Binary128),
    F16 = 24 => TypeKind::WideFloat(crate::wide_float::WideFloat::Binary16),
    SCOPE = 25 => TypeKind::Scope,
}

/// Largest size in bytes of any type: a 48-bit address space, which is what 64-bit hosts
/// actually map. Bigger arrays and structs are compile errors, so size arithmetic cannot overflow.
pub const MAX_SIZE: u64 = 1 << 48;

impl Types {
    /// An empty table holding only the builtin types, laid out for `layout`.
    pub fn new(layout: DataLayout) -> Self {
        Self::scrambled(layout, crate::knobs::type_scramble())
    }

    /// [`Types::new`] with the ids of the types after the builtin ones spread out by `seed`
    /// (`JAIC_TYPE_SCRAMBLE`): a gap at the start and one before each type interned later. A gap
    /// is made of array types no program can name, so type order is the only thing that changes.
    pub fn scrambled(layout: DataLayout, seed: Option<u64>) -> Self {
        let kinds = builtin_kinds();
        let intern = kinds
            .iter()
            .enumerate()
            .map(|(i, k)| (k.clone(), TypeId(i as u32)))
            .collect();

        let mut types = Self {
            kinds,
            intern,
            structs: Vec::new(),
            enums: Vec::new(),
            distincts: Vec::new(),
            builtins: layout.builtins(),
            layout,
            scramble: seed,
            unreachable: 0,
            proc_names: HashMap::default(),
        };

        if let Some(seed) = seed {
            types.leave_gap(crate::knobs::scramble_gap(seed, 0, 1024));
        }

        types
    }

    /// Interns `count` types nothing refers to.
    fn leave_gap(&mut self, count: u32) {
        for _ in 0..count {
            self.unreachable += 1;
            // No array has this many elements, so the type is not any program's.
            let kind = TypeKind::Array {
                elem: TypeId::VOID,
                kind: ArrayKind::Fixed(u64::MAX - self.unreachable),
            };
            let id = TypeId(self.kinds.len() as u32);

            self.kinds.push(kind.clone());
            self.intern.insert(kind, id);
        }
    }

    /// The data layout of the target the types are laid out for.
    pub fn data_layout(&self) -> &DataLayout {
        &self.layout
    }

    /// Offsets and sizes of the builtin aggregates.
    pub fn builtins(&self) -> &BuiltinLayouts {
        &self.builtins
    }

    /// The id of `kind`, adding it when no equal type is interned yet.
    pub fn intern(&mut self, kind: TypeKind) -> TypeId {
        if let Some(&id) = self.intern.get(&kind) {
            return id;
        }

        if let Some(seed) = self.scramble {
            self.leave_gap(crate::knobs::scramble_gap(seed, self.kinds.len() as u64, 4));
        }

        let id = TypeId(self.kinds.len() as u32);

        self.kinds.push(kind.clone());
        self.intern.insert(kind, id);
        id
    }

    /// The id of an interned type, if there is one.
    pub fn find(&self, kind: &TypeKind) -> Option<TypeId> {
        self.intern.get(kind).copied()
    }

    /// How many types are interned.
    pub fn type_count(&self) -> usize {
        self.kinds.len()
    }

    /// The shape of `ty`.
    pub fn kind(&self, ty: TypeId) -> &TypeKind {
        &self.kinds[ty.0 as usize]
    }

    /// The type of a pointer to `to`.
    pub fn pointer(&mut self, to: TypeId) -> TypeId {
        self.intern(TypeKind::Pointer(to))
    }

    /// The type of an array of `elem` of the given `kind`.
    pub fn array(&mut self, elem: TypeId, kind: ArrayKind) -> TypeId {
        self.intern(TypeKind::Array {
            elem,
            kind,
        })
    }

    /// The builtin integer type of `bits` bits; any width but 8, 16 or 32 gives the 64-bit type.
    pub fn int(bits: u8, signed: bool) -> TypeId {
        match (bits, signed) {
            (8, true) => TypeId::S8,
            (16, true) => TypeId::S16,
            (32, true) => TypeId::S32,
            (64, true) => TypeId::S64,
            (8, false) => TypeId::U8,
            (16, false) => TypeId::U16,
            (32, false) => TypeId::U32,
            _ => TypeId::U64,
        }
    }

    /// Adds a struct and returns its type.
    pub fn new_struct(&mut self, info: StructInfo) -> TypeId {
        let id = StructId(self.structs.len() as u32);

        self.structs.push(info);
        self.intern(TypeKind::Struct(id))
    }

    /// Adds an enum and returns its type.
    pub fn new_enum(&mut self, info: EnumInfo) -> TypeId {
        let id = EnumId(self.enums.len() as u32);

        self.enums.push(info);
        self.intern(TypeKind::Enum(id))
    }

    /// The `E.loose` variant of enum type `ty` (created on first use).
    pub fn loose_enum(&mut self, ty: TypeId) -> TypeId {
        let TypeKind::Enum(e) = *self.kind(ty) else {
            return ty;
        };

        if self.enums[e.0 as usize].loose_of.is_some() {
            return ty;
        }

        if let Some(i) = self.enums.iter().position(|x| x.loose_of == Some(ty)) {
            return self.intern(TypeKind::Enum(EnumId(i as u32)));
        }

        let mut info = self.enums[e.0 as usize].clone();

        info.name = Sym::intern(&format!("{}.loose", info.name));
        info.loose_of = Some(ty);
        self.new_enum(info)
    }

    /// Gives the enum type `ty` its members, and its `E.loose` variant if a member's value
    /// already asked for that, which it returns.
    pub(crate) fn set_enum_members(
        &mut self,
        ty: TypeId,
        members: std::sync::Arc<[(Sym, i128)]>,
    ) -> Option<TypeId> {
        let TypeKind::Enum(e) = *self.kind(ty) else {
            return None;
        };
        let first = e.0 as usize;
        // The variant was made after the enum.
        let loose = (first + 1..self.enums.len()).find(|&i| self.enums[i].loose_of == Some(ty));

        self.enums[first].members = members.clone();

        loose.map(|i| {
            self.enums[i].members = members;
            self.intern(TypeKind::Enum(EnumId(i as u32)))
        })
    }

    /// Whether `ty` is an `E.loose` enum.
    pub fn is_loose_enum(&self, ty: TypeId) -> bool {
        matches!(self.kind(ty), TypeKind::Enum(e) if self.enums[e.0 as usize].loose_of.is_some())
    }

    /// Adds a distinct type and returns it.
    pub fn new_distinct(&mut self, info: DistinctInfo) -> TypeId {
        let id = DistinctId(self.distincts.len() as u32);

        self.distincts.push(info);
        self.intern(TypeKind::Distinct(id))
    }

    /// Whether the struct holding `field` converts to its type, by value and through a pointer:
    /// `#as` members do, and so do anonymous structs, which `using` alone lends to the struct.
    pub fn converts(&self, field: &Field) -> bool {
        field.as_
            || field.using
                && self
                    .as_struct(field.ty)
                    .is_some_and(|s| self.is_anonymous_member(s, field.name))
    }

    /// Whether struct `s`, the type of a member called `name`, is written in place without a
    /// name of its own.
    fn is_anonymous_member(&self, s: StructId, name: Option<Sym>) -> bool {
        match self.struct_info(s).name.as_str() {
            // `using name: struct { ... }`: no declaration can have the keyword as its name.
            "struct" => true,
            // `struct { ... }` alone in a body.
            "anonymous" => name.is_none(),
            _ => false,
        }
    }

    /// The struct `id`.
    pub fn struct_info(&self, id: StructId) -> &StructInfo {
        &self.structs[id.0 as usize]
    }

    /// The struct `id`, for modification.
    pub fn struct_info_mut(&mut self, id: StructId) -> &mut StructInfo {
        &mut self.structs[id.0 as usize]
    }

    /// The enum `id`.
    pub fn enum_info(&self, id: EnumId) -> &EnumInfo {
        &self.enums[id.0 as usize]
    }

    /// The struct `ty` is, or `None` when it is another kind of type.
    pub fn as_struct(&self, ty: TypeId) -> Option<StructId> {
        match self.kind(ty) {
            TypeKind::Struct(s) => Some(*s),
            _ => None,
        }
    }

    /// Strip distinct wrappers and enums to the underlying representation type.
    pub fn repr(&self, ty: TypeId) -> TypeId {
        match self.kind(ty) {
            TypeKind::Enum(e) => self.enums[e.0 as usize].base,
            TypeKind::Distinct(d) => self.repr(self.distincts[d.0 as usize].base),
            _ => ty,
        }
    }

    /// Strip distinct wrappers only (enums stay nominal).
    pub fn repr_struct(&self, ty: TypeId) -> TypeId {
        match self.kind(ty) {
            TypeKind::Distinct(d) => self.repr_struct(self.distincts[d.0 as usize].base),
            _ => ty,
        }
    }

    /// Whether `ty` is an integer, through enums and distinct wrappers.
    pub fn is_integer(&self, ty: TypeId) -> bool {
        matches!(self.kind(self.repr(ty)), TypeKind::Int { .. })
    }

    /// Whether `ty` is `f32` or `f64`, through enums and distinct wrappers.
    pub fn is_float(&self, ty: TypeId) -> bool {
        matches!(self.kind(self.repr(ty)), TypeKind::Float { .. })
    }

    /// The format of a wide `long double` type (through distinct wrappers).
    pub fn wide_float(&self, ty: TypeId) -> Option<crate::wide_float::WideFloat> {
        match self.kind(self.repr(ty)) {
            TypeKind::WideFloat(fmt) => Some(fmt.format()),
            _ => None,
        }
    }

    /// The signedness of `s128` or `u128` (through enums and distinct wrappers).
    pub fn wide_int(&self, ty: TypeId) -> Option<bool> {
        match self.kind(self.repr(ty)) {
            TypeKind::WideInt {
                signed,
            } => Some(*signed),
            _ => None,
        }
    }

    /// Whether `ty` is a 16-byte scalar kept in memory: `s128`, `u128`, `float128` or an x87
    /// `long double` (through enums and distinct wrappers).
    pub fn is_wide(&self, ty: TypeId) -> bool {
        matches!(
            self.kind(self.repr(ty)),
            TypeKind::WideInt { .. } | TypeKind::WideFloat(_)
        )
    }

    /// Whether `ty` is a pointer, through distinct wrappers.
    pub fn is_pointer(&self, ty: TypeId) -> bool {
        matches!(self.kind(self.repr(ty)), TypeKind::Pointer(_))
    }

    /// The bit width and signedness of integer type `ty` (through enums and distinct wrappers), or
    /// `None`.
    pub fn int_info(&self, ty: TypeId) -> Option<(u8, bool)> {
        match self.kind(self.repr(ty)) {
            TypeKind::Int {
                bits,
                signed,
            } => Some((*bits, *signed)),
            _ => None,
        }
    }

    /// The type a pointer `ty` points to (through distinct wrappers), or `None`.
    pub fn pointee(&self, ty: TypeId) -> Option<TypeId> {
        match self.kind(self.repr(ty)) {
            TypeKind::Pointer(t) => Some(*t),
            _ => None,
        }
    }

    /// Whether `size_of` may be asked about `ty`: no struct in it is left without a layout (one
    /// whose layout failed, a struct that holds itself).
    pub fn is_laid_out(&self, ty: TypeId) -> bool {
        match self.kind(ty) {
            TypeKind::Struct(s) => self.structs[s.0 as usize].layout == LayoutState::Done,
            TypeKind::Array {
                elem, ..
            } => self.is_laid_out(*elem),
            _ => true,
        }
    }

    /// Size in bytes. Structs must already be laid out. Saturates instead of overflowing; sema
    /// rejects types larger than `MAX_SIZE` when it lays them out.
    pub fn size_of(&self, ty: TypeId) -> u64 {
        match self.kind(ty) {
            TypeKind::Void
            | TypeKind::CompileTimeOnly
            | TypeKind::Scope
            | TypeKind::PolyParam
            | TypeKind::PolyStruct {
                ..
            } => 0,
            TypeKind::Bool => 1,
            TypeKind::Int {
                bits, ..
            }
            | TypeKind::Float {
                bits,
            } => *bits as u64 / 8,
            TypeKind::WideFloat(crate::wide_float::WideFloat::X87) => self.layout.f80_size as u64,
            TypeKind::WideFloat(crate::wide_float::WideFloat::Binary16) => 2,
            TypeKind::WideFloat(
                crate::wide_float::WideFloat::Binary128
                | crate::wide_float::WideFloat::LongBinary128,
            )
            | TypeKind::WideInt {
                ..
            } => 16,
            TypeKind::String => self.builtins.view.size,
            TypeKind::Type | TypeKind::Code => self.layout.ptr_bytes(),
            TypeKind::Any => self.builtins.any.size,
            TypeKind::Pointer(_) | TypeKind::Proc(_) | TypeKind::Null => self.layout.ptr_bytes(),
            TypeKind::Array {
                elem,
                kind,
            } => match kind {
                ArrayKind::Fixed(n) => self.size_of(*elem).saturating_mul(*n),
                ArrayKind::View => self.builtins.view.size,
                ArrayKind::Resizable => self.builtins.resizable.size,
            },
            TypeKind::Struct(s) => {
                debug_assert!(
                    self.structs[s.0 as usize].layout == LayoutState::Done,
                    "struct not laid out"
                );
                self.structs[s.0 as usize].size
            }
            TypeKind::Enum(e) => self.size_of(self.enums[e.0 as usize].base),
            TypeKind::Distinct(d) => self.size_of(self.distincts[d.0 as usize].base),
        }
    }

    /// Whether the size (`size`) or the alignment (`align`) of `ty`, or either for a struct whose
    /// padding follows both, is not the same on every target: pointers and what holds them,
    /// `float80`, and 64-bit numbers where a target aligns them less. Structs must already be
    /// laid out.
    pub fn layout_varies(&self, ty: TypeId, size: bool, align: bool) -> bool {
        let differs = |of: &dyn Fn(&crate::layout::DataLayout) -> u64| {
            let mut all = crate::target::data_layouts().iter().map(of);
            let first = all.next();

            all.any(|v| Some(v) != first)
        };

        match self.kind(ty) {
            TypeKind::Void
            | TypeKind::CompileTimeOnly
            | TypeKind::Scope
            | TypeKind::PolyParam
            | TypeKind::PolyStruct {
                ..
            }
            | TypeKind::Bool
            | TypeKind::WideFloat(
                crate::wide_float::WideFloat::Binary16
                | crate::wide_float::WideFloat::Binary128
                | crate::wide_float::WideFloat::LongBinary128,
            )
            | TypeKind::WideInt {
                ..
            } => false,
            TypeKind::Int {
                bits, ..
            } => align && differs(&|l| l.int_align_of(*bits as u64 / 8)),
            TypeKind::Float {
                bits,
            } => align && differs(&|l| l.float_align_of(*bits as u64 / 8)),
            TypeKind::WideFloat(crate::wide_float::WideFloat::X87) => {
                size && differs(&|l| l.f80_size as u64) || align && differs(&|l| l.f80_align as u64)
            }
            TypeKind::Type
            | TypeKind::Code
            | TypeKind::Pointer(_)
            | TypeKind::Proc(_)
            | TypeKind::Null
            | TypeKind::String
            | TypeKind::Any
            | TypeKind::Array {
                kind: ArrayKind::View | ArrayKind::Resizable,
                ..
            } => {
                size && differs(&|l| l.ptr_bytes()) || align && differs(&|l| l.pointer_align as u64)
            }
            TypeKind::Array {
                elem, ..
            } => self.layout_varies(*elem, size, align),
            TypeKind::Struct(s) => self.structs[s.0 as usize]
                .fields
                .iter()
                .any(|f| self.layout_varies(f.ty, size, true)),
            TypeKind::Enum(e) => self.layout_varies(self.enums[e.0 as usize].base, size, align),
            TypeKind::Distinct(d) => {
                self.layout_varies(self.distincts[d.0 as usize].base, size, align)
            }
        }
    }

    /// Alignment in bytes. Structs must already be laid out.
    pub fn align_of(&self, ty: TypeId) -> u64 {
        match self.kind(ty) {
            TypeKind::Void
            | TypeKind::CompileTimeOnly
            | TypeKind::Scope
            | TypeKind::PolyParam
            | TypeKind::PolyStruct {
                ..
            } => 1,
            TypeKind::Bool => 1,
            TypeKind::Int {
                bits, ..
            } => self.layout.int_align_of(*bits as u64 / 8),
            TypeKind::Float {
                bits,
            } => self.layout.float_align_of(*bits as u64 / 8),
            TypeKind::WideFloat(crate::wide_float::WideFloat::X87) => self.layout.f80_align as u64,
            TypeKind::WideFloat(crate::wide_float::WideFloat::Binary16) => 2,
            // `__int128` and `__float128` are 16-byte aligned in every C ABI that has them.
            TypeKind::WideFloat(
                crate::wide_float::WideFloat::Binary128
                | crate::wide_float::WideFloat::LongBinary128,
            )
            | TypeKind::WideInt {
                ..
            } => 16,
            TypeKind::String => self.builtins.view.align,
            TypeKind::Any => self.builtins.any.align,
            TypeKind::Type | TypeKind::Code => self.layout.pointer_align as u64,
            TypeKind::Pointer(_) | TypeKind::Proc(_) | TypeKind::Null => {
                self.layout.pointer_align as u64
            }
            TypeKind::Array {
                elem,
                kind,
            } => match kind {
                ArrayKind::Fixed(_) => self.align_of(*elem),
                ArrayKind::View => self.builtins.view.align,
                ArrayKind::Resizable => self.builtins.resizable.align,
            },
            TypeKind::Struct(s) => self.structs[s.0 as usize].align.max(1),
            TypeKind::Enum(e) => self.align_of(self.enums[e.0 as usize].base),
            TypeKind::Distinct(d) => self.align_of(self.distincts[d.0 as usize].base),
        }
    }

    /// Where the struct or enum `ty` is declared, looking through the pointers and arrays that
    /// hold it; `None` for any other type.
    pub fn declaration(&self, ty: TypeId) -> Option<Span> {
        let span = match self.kind(ty) {
            TypeKind::Struct(s) => self.structs[s.0 as usize].span,
            TypeKind::Enum(e) => self.enums[e.0 as usize].span,
            TypeKind::Pointer(inner) => return self.declaration(*inner),
            TypeKind::Array {
                elem, ..
            } => return self.declaration(*elem),
            _ => return None,
        };

        (span != Span::NONE).then_some(span)
    }

    /// The spelling for diagnostics and the editor: like [`Self::full_name`], but a long string
    /// argument of a polymorphic struct (a typed query's row, say) is cut short, so the name stays
    /// on one readable line.
    pub fn name(&self, ty: TypeId) -> String {
        self.spell(ty, Spelling::Short)
    }

    /// The spelling for a label with no room for detail (an inlay hint): like [`Self::name`],
    /// but a polymorph instance whose arguments would be cut short is named by its polymorphic
    /// struct alone, so `Row("…")` reads `Row`.
    pub fn label(&self, ty: TypeId) -> String {
        self.spell(ty, Spelling::Label)
    }

    /// Human-readable spelling with every polymorph argument in full.
    /// Anything that names a type for the program or other tools (symbols, debug info, printed
    /// output) uses this one.
    pub fn full_name(&self, ty: TypeId) -> String {
        self.spell(ty, Spelling::Full)
    }

    /// [`Self::full_name`] with each struct declared inside another named after its owner, as
    /// debug information names it: `[] Table(string, s64)::Entry`.
    pub fn debug_name(&self, ty: TypeId) -> String {
        self.spell(ty, Spelling::Debug)
    }

    fn spell(&self, ty: TypeId, mode: Spelling) -> String {
        let short = !matches!(mode, Spelling::Full | Spelling::Debug);

        match self.kind(ty) {
            TypeKind::Void => "void".into(),
            TypeKind::Bool => "bool".into(),
            TypeKind::Int {
                bits,
                signed,
            } => format!(
                "{}{}",
                if *signed {
                    "s"
                } else {
                    "u"
                },
                bits
            ),
            TypeKind::Float {
                bits,
            } => format!("float{bits}"),
            TypeKind::WideFloat(crate::wide_float::WideFloat::Binary128) => "float128".into(),
            TypeKind::WideFloat(crate::wide_float::WideFloat::Binary16) => "float16".into(),
            TypeKind::WideFloat(
                crate::wide_float::WideFloat::X87 | crate::wide_float::WideFloat::LongBinary128,
            ) => "long_double".into(),
            TypeKind::WideInt {
                signed,
            } => if *signed {
                "s128"
            } else {
                "u128"
            }
            .into(),
            TypeKind::String => "string".into(),
            TypeKind::Type => "Type".into(),
            TypeKind::Any => "Any".into(),
            TypeKind::Code => "Code".into(),
            TypeKind::Scope => "Scope".into(),
            TypeKind::Null => "null".into(),
            TypeKind::CompileTimeOnly => "(compile-time entity)".into(),
            TypeKind::PolyParam => "$".into(),
            TypeKind::PolyStruct {
                name, ..
            } => name.to_string(),
            TypeKind::Pointer(t) => format!("*{}", self.spell(*t, mode)),
            TypeKind::Array {
                elem,
                kind,
            } => match kind {
                ArrayKind::Fixed(n) => format!("[{n}] {}", self.spell(*elem, mode)),
                ArrayKind::View => format!("[] {}", self.spell(*elem, mode)),
                ArrayKind::Resizable => format!("[..] {}", self.spell(*elem, mode)),
            },
            TypeKind::Proc(p) => {
                let params: Vec<String> = p.params.iter().map(|t| self.spell(*t, mode)).collect();
                let mut s = format!("({})", params.join(", "));

                if !p.returns.is_empty() {
                    let r: Vec<String> = p.returns.iter().map(|t| self.spell(*t, mode)).collect();

                    s.push_str(" -> ");
                    s.push_str(&r.join(", "));
                }

                if p.cpp_method {
                    s.push_str(" #cpp_method");
                } else if p.c_call {
                    s.push_str(" #c_call");
                }

                s
            }
            TypeKind::Struct(s) => {
                let info = &self.structs[s.0 as usize];

                if mode == Spelling::Debug
                    && let Some(owner) = info.owner
                {
                    return format!(
                        "{}::{}",
                        self.spell(owner, mode),
                        self.spell(ty, Spelling::Full)
                    );
                }

                if info.poly_args.is_empty() {
                    info.name.to_string()
                } else {
                    let args: Vec<String> = info
                        .poly_args
                        .iter()
                        .map(|v| v.render(self, short))
                        .collect();
                    let cut = || {
                        info.poly_args
                            .iter()
                            .zip(&args)
                            .any(|(v, a)| *a != v.render(self, false))
                    };

                    if mode == Spelling::Label && cut() {
                        return info.name.to_string();
                    }

                    format!("{}({})", info.name, args.join(", "))
                }
            }
            TypeKind::Enum(e) => self.enums[e.0 as usize].name.to_string(),
            TypeKind::Distinct(d) => self.distincts[d.0 as usize].name.to_string(),
        }
    }

    /// How many types are interned; the same as `type_count`.
    pub fn count(&self) -> usize {
        self.kinds.len()
    }
}

/// How much of a type's name [`Types::spell`] writes out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Spelling {
    /// Every polymorph argument in full.
    Full,
    /// Long string arguments cut short.
    Short,
    /// A polymorph instance with a cut argument named by its polymorphic struct alone.
    Label,
    /// Every argument in full, and a struct declared inside another as `Owner::Name`.
    Debug,
}

#[cfg(test)]
mod scramble_tests {
    use super::*;
    use crate::layout::DataLayout;

    /// The ids of a chain of pointer types, and the number of types in the table.
    fn chain(seed: Option<u64>) -> (Vec<TypeId>, usize) {
        let mut types = Types::scrambled(DataLayout::host(), seed);
        let mut ty = TypeId::S64;
        let ids = (0..6)
            .map(|_| {
                ty = types.pointer(ty);
                ty
            })
            .collect();

        (ids, types.type_count())
    }

    #[test]
    fn a_seed_moves_type_ids_and_leaves_the_types_alone() {
        let (plain, plain_count) = chain(None);
        let (first, first_count) = chain(Some(1));
        let (second, _) = chain(Some(2));

        assert_eq!(plain_count, 26 + 6);
        assert!(first_count > plain_count);
        assert_ne!(first, plain);
        assert_ne!(first, second);

        // The same seed gives the same ids, and the same type the same id.
        assert_eq!(chain(Some(1)).0, first);

        let mut types = Types::scrambled(DataLayout::host(), Some(1));
        let ptr = types.pointer(TypeId::S64);

        assert_eq!(types.pointer(TypeId::S64), ptr);
        assert_eq!(*types.kind(ptr), TypeKind::Pointer(TypeId::S64));
        assert_eq!(types.pointer(TypeId::VOID), TypeId::VOID_PTR);
    }
}
