//! Text for program values, shared by the compile-time debugger (`debug.rs`) and by the
//! editor's hover on `#run` results.
//!
//! The rules are those of `editors/debugger/jai_values.py`, which the lldb and gdb visualizers
//! use: a `string` as text, views and arrays as their elements, `Any` as `(type) value`, enums
//! by name and `enum_flags` as `A | B`, pointers as addresses. Everything works on a [`Memory`]
//! that may refuse a read (a value never shows more than `<unreadable>` for one), and on
//! [`Types`], which describes a type either from `Program::debug_types` (a variable's type) or
//! from the `Type_Info` record in program memory (what an `Any` or a `Type` value points to).
//!
//! No function here runs program code or writes memory.
use crate::ir::{DebugTagValue, DebugType, DebugTypeKind};

mod members;

use members::Table;
pub use members::{TagValue, Tags, path_to};

/// A type: a key of `Program::debug_types`, or `INFO | address` of a `Type_Info` record.
pub type TypeRef = u64;

/// Marks a [`TypeRef`] that names a `Type_Info` record in program memory.
pub const INFO: TypeRef = 1 << 63;

/// Longest string shown in full; a longer one ends in `...`.
const STRING_LIMIT: usize = 1024;

/// Elements and members shown in an inline summary.
const INLINE_ELEMENTS: u64 = 16;

/// Nesting shown in an inline summary.
const INLINE_DEPTH: usize = 4;

/// Reads of program memory that can fail.
pub trait Memory {
    fn read(&self, addr: u64, len: usize) -> Option<Vec<u8>>;
}

/// A member of a struct or union.
#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub ty: TypeRef,
    pub offset: u64,
    /// Declared `using`: the holder also reaches this member's members by their own names.
    pub using: bool,
}

/// What a type is, with the types it is made of by reference.
#[derive(Clone, Debug)]
pub enum Shape {
    Void,
    Bool,
    Int {
        signed: bool,
    },
    Char,
    Float,
    String,
    Pointer(TypeRef),
    Procedure,
    Struct {
        fields: Vec<Field>,
        union: bool,
        /// For a tagged union.
        tags: Option<Box<Tags>>,
    },
    /// `[] T`
    View(TypeRef),
    /// `[..] T`
    Resizable(TypeRef),
    Array {
        elem: TypeRef,
        count: u64,
    },
    Enum {
        members: Vec<(String, i64)>,
        flags: bool,
    },
    Any,
    Type,
    Other(String),
}

/// Describes types.
pub trait Types {
    fn size(&self, ty: TypeRef) -> u64;
    fn name(&self, ty: TypeRef) -> String;
    fn shape(&self, ty: TypeRef) -> Shape;

    /// The type called `name`, for a cast in an expression; `None` when no type or several
    /// different ones have the name.
    fn named(&self, _name: &str) -> Option<TypeRef> {
        None
    }

    /// How many different types are called `name`.
    fn namesakes(&self, _name: &str) -> usize {
        0
    }
}

/// A value found at an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub addr: u64,
    pub ty: TypeRef,
}

/// A member or element of a value.
#[derive(Clone, Debug)]
pub struct Child {
    pub name: String,
    pub place: Place,
}

/// A value read for comparison.
#[derive(Clone, Debug, PartialEq)]
pub enum Scalar {
    Int(i128),
    Float(f64),
    Bool(bool),
    Text(String),
    Pointer(u64),
}

/// Types from debug information (`Program::debug_types`, or a table made for one value), and
/// from `Type_Info` records in `memory`.
pub struct ProgramTypes<'a, M: Memory> {
    pub debug_types: &'a crate::fxhash::HashMap<u32, DebugType>,
    pub memory: &'a M,
}

// Type_Info_Tag (stdlib/prelude/reflection.jai).
const T_INTEGER: u32 = 0;
const T_FLOAT: u32 = 1;
const T_BOOL: u32 = 2;
const T_STRING: u32 = 3;
const T_POINTER: u32 = 4;
const T_PROCEDURE: u32 = 5;
const T_VOID: u32 = 6;
const T_STRUCT: u32 = 7;
const T_ARRAY: u32 = 8;
const T_ANY: u32 = 10;
const T_ENUM: u32 = 11;
const T_TYPE: u32 = 13;
const T_CODE: u32 = 14;
const T_VARIANT: u32 = 18;

const STRUCT_MEMBER_SIZE: u64 = 64;
const ENUM_FLAGS: u64 = 1;
const MEMBER_CONSTANT: u64 = 1;
const MEMBER_USING: u64 = 4;

fn le(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .take(8)
        .rev()
        .fold(0, |acc, &b| (acc << 8) | u64::from(b))
}

fn sign_extend(value: u64, bytes: u64) -> i64 {
    let bits = bytes.clamp(1, 8) * 8;

    if bits == 64 {
        value as i64
    } else {
        ((value << (64 - bits)) as i64) >> (64 - bits)
    }
}

impl<M: Memory> ProgramTypes<'_, M> {
    fn u(&self, addr: u64, size: usize) -> Option<u64> {
        self.memory.read(addr, size).map(|b| le(&b))
    }

    fn s(&self, addr: u64, size: usize) -> Option<i64> {
        self.u(addr, size).map(|v| sign_extend(v, size as u64))
    }

    /// The text of a `string` at `addr`.
    fn text(&self, addr: u64) -> Option<String> {
        let count = self.s(addr, 8)?;
        let data = self.u(addr + 8, 8)?;

        read_text(self.memory, data, count)
    }

    fn debug(&self, key: u64) -> Option<&DebugType> {
        self.debug_types.get(&(key as u32))
    }

    fn debug_shape(&self, ty: &DebugType) -> Shape {
        let field = |name: &str| match &ty.kind {
            DebugTypeKind::Struct {
                fields, ..
            } => fields.iter().find(|f| f.name == name),
            _ => None,
        };
        let pointee = |name: &str| {
            field(name)
                .and_then(|f| self.debug(u64::from(f.ty)))
                .and_then(|p| match p.kind {
                    DebugTypeKind::Pointer(t) => Some(u64::from(t)),
                    _ => None,
                })
        };

        match &ty.kind {
            DebugTypeKind::Void => Shape::Void,
            DebugTypeKind::Bool => Shape::Bool,
            DebugTypeKind::Int {
                signed,
            } => Shape::Int {
                signed: *signed,
            },
            DebugTypeKind::Char => Shape::Char,
            DebugTypeKind::Float => Shape::Float,
            DebugTypeKind::Pointer(t) => Shape::Pointer(u64::from(*t)),
            DebugTypeKind::Struct {
                fields,
                union,
                tags,
            } => {
                if ty.name == "string" {
                    Shape::String
                } else if ty.name == "Any" {
                    Shape::Any
                } else if ty.name.starts_with("[] ")
                    && let Some(elem) = pointee("data")
                {
                    Shape::View(elem)
                } else if ty.name.starts_with("[..] ")
                    && let Some(elem) = pointee("data")
                {
                    Shape::Resizable(elem)
                } else {
                    Shape::Struct {
                        fields: fields
                            .iter()
                            .map(|f| Field {
                                name: f.name.clone(),
                                ty: u64::from(f.ty),
                                offset: f.offset,
                                using: f.using,
                            })
                            .collect(),
                        union: *union,
                        tags: tags.as_ref().map(|tags| {
                            let value = |value| match value {
                                DebugTagValue::Int(v) => TagValue::Bits(v as u64),
                                DebugTagValue::Type(key) => TagValue::Type(u64::from(key)),
                            };

                            Box::new(Tags {
                                tag: tags.tag as usize,
                                cases: tags
                                    .cases
                                    .iter()
                                    .map(|&(v, field)| (value(v), field as usize))
                                    .collect(),
                            })
                        }),
                    }
                }
            }
            DebugTypeKind::Array {
                elem,
                count,
            } => Shape::Array {
                elem: u64::from(*elem),
                count: *count,
            },
            DebugTypeKind::Enum {
                members,
                flags,
                ..
            } => Shape::Enum {
                members: members.clone(),
                flags: *flags,
            },
            DebugTypeKind::Typedef(t) => {
                if ty.name == "Type" {
                    Shape::Type
                } else {
                    self.shape(u64::from(*t))
                }
            }
        }
    }

    fn info_shape(&self, info: u64) -> Shape {
        let (Some(tag), Some(size)) = (self.u(info, 4), self.s(info + 8, 8)) else {
            return Shape::Other("<unreadable type>".into());
        };
        let ptr = |at: u64| self.u(at, 8).unwrap_or(0) | INFO;

        match tag as u32 {
            T_INTEGER => Shape::Int {
                signed: self.u(info + 16, 1).unwrap_or(0) != 0,
            },
            T_FLOAT => Shape::Float,
            T_BOOL => Shape::Bool,
            T_STRING => Shape::String,
            T_POINTER => Shape::Pointer(ptr(info + 16)),
            T_PROCEDURE => Shape::Procedure,
            T_VOID => Shape::Void,
            T_ANY => Shape::Any,
            T_TYPE => Shape::Type,
            T_ARRAY => {
                let elem = ptr(info + 16);

                match self.u(info + 24, 2).unwrap_or(0) {
                    0 => Shape::Array {
                        elem,
                        count: self.s(info + 32, 8).unwrap_or(0).max(0) as u64,
                    },
                    1 => Shape::View(elem),
                    _ => Shape::Resizable(elem),
                }
            }
            T_ENUM => {
                let count = self
                    .s(info + 40, 8)
                    .unwrap_or(0)
                    .min(self.s(info + 56, 8).unwrap_or(0))
                    .clamp(0, 4096) as u64;
                let names = self.u(info + 48, 8).unwrap_or(0);
                let values = self.u(info + 64, 8).unwrap_or(0);
                let members = (0..count)
                    .map(|i| {
                        (
                            self.text(names + i * 16).unwrap_or_default(),
                            self.s(values + i * 8, 8).unwrap_or(0),
                        )
                    })
                    .collect();

                Shape::Enum {
                    members,
                    flags: self.u(info + 72, 2).unwrap_or(0) & ENUM_FLAGS != 0,
                }
            }
            T_STRUCT => {
                let count = self.s(info + 64, 8).unwrap_or(0).clamp(0, 256) as u64;
                let data = self.u(info + 72, 8).unwrap_or(0);
                let mut fields = Vec::new();
                // The field each member is, which constants are not.
                let mut field_of = Vec::new();

                for i in 0..count {
                    let m = data + i * STRUCT_MEMBER_SIZE;
                    let (Some(offset), Some(flags)) = (self.s(m + 24, 8), self.u(m + 32, 4)) else {
                        field_of.push(None);
                        continue;
                    };

                    if flags & MEMBER_CONSTANT != 0 || offset < 0 {
                        field_of.push(None);
                        continue;
                    }

                    field_of.push(Some(fields.len()));
                    fields.push(Field {
                        name: self.text(m).unwrap_or_default(),
                        ty: ptr(m + 16),
                        offset: offset as u64,
                        using: flags & MEMBER_USING != 0,
                    });
                }

                // The tag is the first field.
                let bindings = self.s(info + 144, 8).unwrap_or(0).clamp(0, 256) as u64;
                let at = self.u(info + 152, 8).unwrap_or(0);
                let cases: Vec<(TagValue, usize)> = (0..bindings)
                    .filter_map(|i| {
                        let value = self.u(at + i * 16, 8)?;
                        let member = usize::try_from(self.s(at + i * 16 + 8, 4)?).ok()?;

                        Some((TagValue::Bits(value), (*field_of.get(member)?)?))
                    })
                    .collect();
                let tags = (!cases.is_empty()).then(|| {
                    Box::new(Tags {
                        tag: 0,
                        cases,
                    })
                });

                Shape::Struct {
                    fields,
                    union: false,
                    tags,
                }
            }
            T_VARIANT => self.shape(ptr(info + 32)),
            T_CODE => Shape::Other("Code".into()),
            other => Shape::Other(format!("<tag {other}>{size}")),
        }
    }

    fn info_name(&self, info: u64, depth: usize) -> String {
        if info == 0 {
            return "null".into();
        }

        if depth > 8 {
            return "...".into();
        }

        let (Some(tag), Some(size)) = (self.u(info, 4), self.s(info + 8, 8)) else {
            return "<unreadable>".into();
        };
        let inner = |at: u64| self.info_name(self.u(at, 8).unwrap_or(0), depth + 1);

        match tag as u32 {
            T_INTEGER => format!(
                "{}{}",
                if self.u(info + 16, 1).unwrap_or(0) != 0 {
                    's'
                } else {
                    'u'
                },
                size * 8
            ),
            T_FLOAT => format!("float{}", size * 8),
            T_BOOL => "bool".into(),
            T_STRING => "string".into(),
            T_VOID => "void".into(),
            T_ANY => "Any".into(),
            T_TYPE => "Type".into(),
            T_CODE => "Code".into(),
            T_POINTER => format!("*{}", inner(info + 16)),
            T_ARRAY => {
                let elem = inner(info + 16);

                match self.u(info + 24, 2).unwrap_or(0) {
                    0 => format!("[{}] {elem}", self.s(info + 32, 8).unwrap_or(0)),
                    1 => format!("[] {elem}"),
                    _ => format!("[..] {elem}"),
                }
            }
            T_STRUCT | T_ENUM | T_VARIANT => self.text(info + 16).unwrap_or_default(),
            T_PROCEDURE => "procedure".into(),
            other => format!("tag {other}"),
        }
    }
}

/// `count` bytes of text at `data`, or `None` when they cannot be read.
fn read_text(memory: &impl Memory, data: u64, count: i64) -> Option<String> {
    if count < 0 {
        return None;
    }

    let shown = (count as usize).min(STRING_LIMIT);
    let bytes = if shown == 0 {
        Vec::new()
    } else {
        memory.read(data, shown)?
    };
    let mut text = String::from_utf8_lossy(&bytes).into_owned();

    if count as usize > shown {
        text.push_str("...");
    }

    Some(text)
}

impl<M: Memory> ProgramTypes<'_, M> {
    /// The keys of the different types called `name`; of those that are alike, the lowest.
    fn with_name(&self, name: &str) -> Vec<u32> {
        let mut keys: Vec<u32> = self
            .debug_types
            .iter()
            .filter(|(_, ty)| ty.name == name)
            .map(|(&key, _)| key)
            .collect();
        let mut seen = Vec::new();

        keys.sort_unstable();
        keys.retain(|key| {
            let ty = &self.debug_types[key];
            let shape = format!("{} {:?}", ty.size, ty.kind);
            let new = !seen.contains(&shape);

            seen.push(shape);
            new
        });
        keys
    }
}

impl<M: Memory> Types for ProgramTypes<'_, M> {
    fn named(&self, name: &str) -> Option<TypeRef> {
        match self.with_name(name)[..] {
            [key] => Some(u64::from(key)),
            _ => None,
        }
    }

    fn namesakes(&self, name: &str) -> usize {
        self.with_name(name).len()
    }

    fn size(&self, ty: TypeRef) -> u64 {
        if ty & INFO != 0 {
            return self.s((ty & !INFO) + 8, 8).unwrap_or(0).max(0) as u64;
        }

        self.debug(ty).map_or(0, |t| t.size)
    }

    fn name(&self, ty: TypeRef) -> String {
        if ty & INFO != 0 {
            return self.info_name(ty & !INFO, 0);
        }

        self.debug(ty)
            .map_or_else(|| "<unknown type>".into(), |t| t.name.clone())
    }

    fn shape(&self, ty: TypeRef) -> Shape {
        if ty & INFO != 0 {
            return self.info_shape(ty & !INFO);
        }

        self.debug(ty).map_or_else(
            || Shape::Other("<unknown type>".into()),
            |t| self.debug_shape(t),
        )
    }
}

/// The text of a float that reads back as the same value: plain digits for ordinary
/// magnitudes, an exponent for very small and very large ones.
fn float_text(value: f64, single: bool) -> String {
    let magnitude = value.abs();
    let mut text = match (
        single,
        magnitude != 0.0 && !(1e-5..1e16).contains(&magnitude),
    ) {
        (true, true) => format!("{:e}", value as f32),
        (true, false) => format!("{}", value as f32),
        (false, true) => format!("{value:e}"),
        (false, false) => format!("{value}"),
    };

    if value.is_finite() && !text.contains(['.', 'e']) {
        text.push_str(".0");
    }

    text
}

/// A string as the debuggers quote it.
fn quote(text: &str) -> String {
    let mut out = String::from("\"");

    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }

    out.push('"');
    out
}

/// An enum value as its member's name, or for `enum_flags` as `A | B`.
pub fn enum_text(value: i64, members: &[(String, i64)], flags: bool) -> String {
    if let Some((name, _)) = members.iter().find(|(_, v)| *v == value) {
        return name.clone();
    }

    if !flags {
        return value.to_string();
    }

    if value == 0 {
        return "0".into();
    }

    let mut parts = Vec::new();
    let mut covered = 0i64;

    for (name, member) in members {
        if *member != 0 && value & member == *member && covered & member != *member {
            parts.push(name.clone());
            covered |= member;
        }
    }

    let rest = value & !covered;

    if rest != 0 {
        parts.push(format!("{rest:#x}"));
    }

    parts.join(" | ")
}

/// The value of type `ty` at `addr`, on one line.
pub fn summary(types: &impl Types, memory: &impl Memory, place: Place) -> String {
    summarize(types, memory, place, 0)
}

fn summarize(types: &impl Types, memory: &impl Memory, place: Place, depth: usize) -> String {
    const GONE: &str = "<unreadable>";

    if depth > INLINE_DEPTH {
        return "{...}".into();
    }

    let Place {
        addr,
        ty,
    } = place;
    let size = types.size(ty) as usize;
    let read = |len: usize| memory.read(addr, len);

    match types.shape(ty) {
        Shape::Void => "void".into(),
        Shape::Bool => read(1).map_or(GONE.into(), |b| (b[0] != 0).to_string()),
        Shape::Int {
            signed,
        } => read(size.clamp(1, 16)).map_or(GONE.into(), |b| {
            if size > 8 {
                let value = b
                    .iter()
                    .rev()
                    .fold(0u128, |acc, &x| (acc << 8) | u128::from(x));

                if signed && b.last().is_some_and(|x| x & 0x80 != 0) {
                    (value as i128).to_string()
                } else {
                    value.to_string()
                }
            } else if signed {
                sign_extend(le(&b), size as u64).to_string()
            } else {
                le(&b).to_string()
            }
        }),
        Shape::Char => read(1).map_or(GONE.into(), |b| {
            let c = b[0];

            if (0x20..0x7f).contains(&c) {
                format!("{c} '{}'", c as char)
            } else {
                c.to_string()
            }
        }),
        Shape::Float => read(size.clamp(4, 8)).map_or(GONE.into(), |b| {
            if size == 4 {
                float_text(
                    f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    true,
                )
            } else {
                float_text(
                    f64::from_le_bytes(b[..8].try_into().expect("8 bytes")),
                    false,
                )
            }
        }),
        Shape::String => read(16)
            .and_then(|b| read_text(memory, le(&b[8..]), sign_extend(le(&b[..8]), 8)))
            .map_or(GONE.into(), |t| quote(&t)),
        Shape::Pointer(_) | Shape::Procedure => read(8).map_or(GONE.into(), |b| match le(&b) {
            0 => "null".into(),
            p => format!("{p:#x}"),
        }),
        Shape::Enum {
            members,
            flags,
        } => read(size.clamp(1, 8)).map_or(GONE.into(), |b| {
            let mut value = sign_extend(le(&b), size as u64);

            if flags && value < 0 && size < 8 {
                value &= (1i64 << (size * 8)) - 1;
            }

            enum_text(value, &members, flags)
        }),
        Shape::Type => read(8).map_or(GONE.into(), |b| match le(&b) {
            0 => "null".into(),
            info => types.name(INFO | info),
        }),
        Shape::Any => read(16).map_or(GONE.into(), |b| match (le(&b[..8]), le(&b[8..])) {
            (0, _) => "(null)".into(),
            (info, value) => format!(
                "({}) {}",
                types.name(INFO | info),
                summarize(
                    types,
                    memory,
                    Place {
                        addr: value,
                        ty: INFO | info
                    },
                    depth + 1
                )
            ),
        }),
        Shape::Array {
            ..
        }
        | Shape::View(_)
        | Shape::Resizable(_) => {
            let kids = elements(types, memory, place);

            match kids {
                None => GONE.into(),
                Some((count, elems)) => {
                    let mut shown: Vec<String> = elems
                        .iter()
                        .take(INLINE_ELEMENTS as usize)
                        .map(|c| summarize(types, memory, c.place, depth + 1))
                        .collect();

                    if count > INLINE_ELEMENTS {
                        shown.push("...".into());
                    }

                    format!("[{}]", shown.join(", "))
                }
            }
        }
        Shape::Struct {
            union, ..
        } => {
            let table = Table::at(types, memory, place);
            let (members, between) = if let Some(table) = &table {
                (
                    table.entries(types, memory, 0, INLINE_ELEMENTS),
                    table.count,
                )
            } else {
                let members = members::shown(types, memory, place);
                let count = members.len() as u64;

                (members, count)
            };
            let mut parts: Vec<String> = members
                .iter()
                .take(INLINE_ELEMENTS as usize)
                .map(|member| {
                    // A table's entry is named by its key, shown as the key is.
                    let name = if table.is_some() {
                        &member.name[1..member.name.len() - 1]
                    } else {
                        &member.name
                    };

                    format!(
                        "{name} = {}",
                        summarize(types, memory, member.place, depth + 1)
                    )
                })
                .collect();

            if between > INLINE_ELEMENTS {
                parts.push("...".into());
            }

            if union && parts.is_empty() {
                "{}".into()
            } else {
                format!("{{{}}}", parts.join(", "))
            }
        }
        Shape::Other(text) => format!("<{text}>"),
    }
}

/// The element count of an array or view at `place`, and its first elements.
fn elements(types: &impl Types, memory: &impl Memory, place: Place) -> Option<(u64, Vec<Child>)> {
    let (elem, count, data) = match types.shape(place.ty) {
        Shape::Array {
            elem,
            count,
        } => (elem, count, place.addr),
        Shape::View(elem) | Shape::Resizable(elem) => {
            let b = memory.read(place.addr, 16)?;
            let count = sign_extend(le(&b[..8]), 8);

            if count < 0 {
                return None;
            }

            (elem, count as u64, le(&b[8..]))
        }
        _ => return None,
    };
    let size = types.size(elem).max(1);
    let kids = (0..count.min(INLINE_ELEMENTS))
        .map(|i| Child {
            name: format!("[{i}]"),
            place: Place {
                addr: data + i * size,
                ty: elem,
            },
        })
        .collect();

    Some((count, kids))
}

/// How many children `place` has, and whether to page them by index (`indexed`).
pub fn child_count(types: &impl Types, memory: &impl Memory, place: Place) -> (u64, bool) {
    match types.shape(place.ty) {
        Shape::Struct {
            ..
        } => {
            let count = match Table::at(types, memory, place) {
                Some(table) => table.count,
                None => members::shown(types, memory, place).len() as u64,
            };

            (count, false)
        }
        Shape::Array {
            count, ..
        } => (count, true),
        Shape::View(_) | Shape::Resizable(_) => (
            memory
                .read(place.addr, 8)
                .map_or(0, |b| sign_extend(le(&b), 8).max(0) as u64),
            true,
        ),
        Shape::Pointer(t) if !matches!(types.shape(t), Shape::Void) => (1, false),
        Shape::Any => (1, false),
        _ => (0, false),
    }
}

/// The children of `place` from `start`, at most `count`.
pub fn children(
    types: &impl Types,
    memory: &impl Memory,
    place: Place,
    start: u64,
    count: u64,
) -> Vec<Child> {
    let end = start.saturating_add(count);

    match types.shape(place.ty) {
        Shape::Struct {
            ..
        } => match Table::at(types, memory, place) {
            Some(table) => table.entries(types, memory, start, count),
            None => members::shown(types, memory, place)
                .into_iter()
                .skip(usize::try_from(start).unwrap_or(usize::MAX))
                .take(usize::try_from(count).unwrap_or(usize::MAX))
                .collect(),
        },
        Shape::Array {
            elem,
            count: n,
        } => {
            let size = types.size(elem).max(1);

            (start..end.min(n))
                .map(|i| Child {
                    name: format!("[{i}]"),
                    place: Place {
                        addr: place.addr + i * size,
                        ty: elem,
                    },
                })
                .collect()
        }
        Shape::View(elem) | Shape::Resizable(elem) => {
            let Some(b) = memory.read(place.addr, 16) else {
                return Vec::new();
            };
            let n = sign_extend(le(&b[..8]), 8).max(0) as u64;
            let (data, size) = (le(&b[8..]), types.size(elem).max(1));

            (start..end.min(n))
                .map(|i| Child {
                    name: format!("[{i}]"),
                    place: Place {
                        addr: data + i * size,
                        ty: elem,
                    },
                })
                .collect()
        }
        Shape::Pointer(t) => memory
            .read(place.addr, 8)
            .map(|b| le(&b))
            .filter(|&p| p != 0)
            .map_or_default(|p| {
                vec![Child {
                    name: "*".into(),
                    place: Place {
                        addr: p,
                        ty: t,
                    },
                }]
            }),
        Shape::Any => memory
            .read(place.addr, 16)
            .filter(|b| le(&b[..8]) != 0)
            .map_or_default(|b| {
                vec![Child {
                    name: "value".into(),
                    place: Place {
                        addr: le(&b[8..]),
                        ty: INFO | le(&b[..8]),
                    },
                }]
            }),
        _ => Vec::new(),
    }
}

/// The value at `place` for a comparison, when it is a number, a bool, text or a pointer.
pub fn scalar(types: &impl Types, memory: &impl Memory, place: Place) -> Option<Scalar> {
    let size = types.size(place.ty) as usize;

    match types.shape(place.ty) {
        Shape::Bool => Some(Scalar::Bool(memory.read(place.addr, 1)?[0] != 0)),
        Shape::Char => Some(Scalar::Int(i128::from(memory.read(place.addr, 1)?[0]))),
        Shape::Int {
            signed,
        } => {
            let b = memory.read(place.addr, size.clamp(1, 8))?;

            Some(Scalar::Int(if signed {
                i128::from(sign_extend(le(&b), size as u64))
            } else {
                i128::from(le(&b))
            }))
        }
        Shape::Enum {
            ..
        } => {
            let b = memory.read(place.addr, size.clamp(1, 8))?;

            Some(Scalar::Int(i128::from(sign_extend(le(&b), size as u64))))
        }
        Shape::Float => {
            let b = memory.read(place.addr, size.clamp(4, 8))?;

            Some(Scalar::Float(if size == 4 {
                f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            } else {
                f64::from_le_bytes(b[..8].try_into().ok()?)
            }))
        }
        Shape::Pointer(_) | Shape::Procedure => {
            Some(Scalar::Pointer(le(&memory.read(place.addr, 8)?)))
        }
        Shape::String => {
            let b = memory.read(place.addr, 16)?;

            Some(Scalar::Text(read_text(
                memory,
                le(&b[8..]),
                sign_extend(le(&b[..8]), 8),
            )?))
        }
        _ => None,
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "these tests build host-order memory images for a formatter that reads the host layout"
)]
mod tests {
    use super::*;

    /// Memory that is a block of bytes at an address, with types described by a table.
    struct Block {
        at: u64,
        bytes: Vec<u8>,
    }

    impl Memory for Block {
        fn read(&self, addr: u64, len: usize) -> Option<Vec<u8>> {
            let start = addr.checked_sub(self.at)? as usize;

            self.bytes.get(start..start + len).map(<[u8]>::to_vec)
        }
    }

    struct Table(Vec<(TypeRef, &'static str, u64, Shape)>);

    impl Types for Table {
        fn size(&self, ty: TypeRef) -> u64 {
            self.0.iter().find(|t| t.0 == ty).map_or(0, |t| t.2)
        }

        fn name(&self, ty: TypeRef) -> String {
            self.0
                .iter()
                .find(|t| t.0 == ty)
                .map_or("?".into(), |t| t.1.into())
        }

        fn shape(&self, ty: TypeRef) -> Shape {
            self.0
                .iter()
                .find(|t| t.0 == ty)
                .map_or(Shape::Other("?".into()), |t| t.3.clone())
        }
    }

    const BASE: u64 = 0x1000;

    fn show(types: &Table, bytes: Vec<u8>, ty: TypeRef) -> String {
        summary(
            types,
            &Block {
                at: BASE,
                bytes,
            },
            Place {
                addr: BASE,
                ty,
            },
        )
    }

    fn table() -> Table {
        Table(vec![
            (
                1,
                "s32",
                4,
                Shape::Int {
                    signed: true,
                },
            ),
            (
                2,
                "u8",
                1,
                Shape::Int {
                    signed: false,
                },
            ),
            (3, "float64", 8, Shape::Float),
            (4, "float32", 4, Shape::Float),
            (5, "bool", 1, Shape::Bool),
            (6, "*s32", 8, Shape::Pointer(1)),
            (
                7,
                "Pair",
                8,
                Shape::Struct {
                    fields: vec![
                        Field {
                            name: "a".into(),
                            ty: 1,
                            offset: 0,
                            using: false,
                        },
                        Field {
                            name: "b".into(),
                            ty: 1,
                            offset: 4,
                            using: false,
                        },
                    ],
                    union: false,
                    tags: None,
                },
            ),
            (
                8,
                "[3] s32",
                12,
                Shape::Array {
                    elem: 1,
                    count: 3,
                },
            ),
            (9, "string", 16, Shape::String),
            (10, "[] s32", 16, Shape::View(1)),
            (
                11,
                "Color",
                4,
                Shape::Enum {
                    members: vec![("RED".into(), 0), ("GREEN".into(), 1)],
                    flags: false,
                },
            ),
            (
                12,
                "Flags",
                4,
                Shape::Enum {
                    members: vec![("A".into(), 1), ("B".into(), 2), ("C".into(), 4)],
                    flags: true,
                },
            ),
            (13, "char", 1, Shape::Char),
        ])
    }

    #[test]
    fn integers_floats_and_bools() {
        let t = table();

        assert_eq!(show(&t, (-5i32).to_le_bytes().to_vec(), 1), "-5");
        assert_eq!(show(&t, vec![200], 2), "200");
        assert_eq!(show(&t, 1.5f64.to_le_bytes().to_vec(), 3), "1.5");
        assert_eq!(show(&t, 2.0f64.to_le_bytes().to_vec(), 3), "2.0");
        assert_eq!(show(&t, 0.1f32.to_le_bytes().to_vec(), 4), "0.1");
        assert_eq!(show(&t, 3.5e-323f64.to_le_bytes().to_vec(), 3), "3.5e-323");
        assert_eq!(show(&t, 1e20f64.to_le_bytes().to_vec(), 3), "1e20");
        assert_eq!(show(&t, vec![1], 5), "true");
        assert_eq!(show(&t, vec![65], 13), "65 'A'");
    }

    #[test]
    fn pointers_and_structs() {
        let t = table();

        assert_eq!(show(&t, 0u64.to_le_bytes().to_vec(), 6), "null");
        assert_eq!(show(&t, 0x2000u64.to_le_bytes().to_vec(), 6), "0x2000");

        let mut pair = 1i32.to_le_bytes().to_vec();

        pair.extend(2i32.to_le_bytes());
        assert_eq!(show(&t, pair, 7), "{a = 1, b = 2}");
    }

    #[test]
    fn arrays_views_and_strings() {
        let t = table();
        let mut array = Vec::new();

        for v in [7i32, 8, 9] {
            array.extend(v.to_le_bytes());
        }

        assert_eq!(show(&t, array.clone(), 8), "[7, 8, 9]");

        // A view whose data follows it in the same block.
        let mut view = 3i64.to_le_bytes().to_vec();

        view.extend((BASE + 16).to_le_bytes());
        view.extend(array);
        assert_eq!(show(&t, view, 10), "[7, 8, 9]");

        let mut string = 6i64.to_le_bytes().to_vec();

        string.extend((BASE + 16).to_le_bytes());
        string.extend(b"he\"llo");
        assert_eq!(show(&t, string, 9), "\"he\\\"llo\"");
    }

    #[test]
    fn long_arrays_end_in_an_ellipsis_and_a_negative_count_is_unreadable() {
        let t = table();
        let mut view = 40i64.to_le_bytes().to_vec();

        view.extend((BASE + 16).to_le_bytes());
        view.extend(vec![0u8; 160]);
        assert!(show(&t, view, 10).ends_with(", ...]"));

        let mut bad = (-1i64).to_le_bytes().to_vec();

        bad.extend(0u64.to_le_bytes());
        assert_eq!(show(&t, bad, 10), "<unreadable>");
    }

    #[test]
    fn enums_by_name_and_flags_as_a_union() {
        let t = table();

        assert_eq!(show(&t, 1i32.to_le_bytes().to_vec(), 11), "GREEN");
        assert_eq!(show(&t, 9i32.to_le_bytes().to_vec(), 11), "9");
        assert_eq!(show(&t, 5i32.to_le_bytes().to_vec(), 12), "A | C");
        assert_eq!(show(&t, 0i32.to_le_bytes().to_vec(), 12), "0");
        assert_eq!(show(&t, 9i32.to_le_bytes().to_vec(), 12), "A | 0x8");
    }

    #[test]
    fn a_read_that_fails_shows_unreadable_instead_of_failing() {
        let t = table();

        assert_eq!(show(&t, vec![1], 1), "<unreadable>");
        assert_eq!(show(&t, vec![], 9), "<unreadable>");
    }

    #[test]
    fn children_are_found_by_index_and_page() {
        let t = table();
        let mut array = Vec::new();

        for v in [7i32, 8, 9] {
            array.extend(v.to_le_bytes());
        }

        let memory = Block {
            at: BASE,
            bytes: array,
        };
        let place = Place {
            addr: BASE,
            ty: 8,
        };

        assert_eq!(child_count(&t, &memory, place), (3, true));

        let page = children(&t, &memory, place, 1, 5);

        assert_eq!(
            page.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["[1]", "[2]"]
        );
        assert_eq!(scalar(&t, &memory, page[0].place), Some(Scalar::Int(8)));
    }
}
