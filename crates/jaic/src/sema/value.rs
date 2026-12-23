//! Compile-time values.
use std::sync::Arc;

use crate::diagnostics::Code;
use crate::ir::Reloc;
use crate::types::{TypeId, Types};

/// Index into `ProcState::procs`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct ProcId(pub u32);

/// Index into `Namespaces::modules`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct ModuleId(pub u32);

/// Index into `TypeState::poly_structs`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct PolyStructId(pub u32);

/// Index into `Namespaces::libraries`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct LibraryId(pub u32);

/// Index into `ProcState::codes`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct CodeId(pub u32);

/// A constant. Scalars are stored canonically: integers sign- or zero-extended
/// according to their type, floats as f64.
#[derive(Clone, Debug)]
pub enum Value {
    Int(i128),
    /// The second component retains a lexical requirement for float64 through
    /// untyped aliases and folding. Explicit/typed conversions clear it.
    Float(f64, crate::lexer::FloatLiteralPrecision),
    Bool(bool),
    String(Arc<[u8]>),
    Type(TypeId),
    Null,
    Proc(ProcId),
    /// Raw bytes of an aggregate (struct/array/Any...) plus pointer relocations.
    Bytes(Arc<Aggregate>),
    Code(CodeId),
    /// A scope of the program being compiled, from `#scope_caller`. Only a macro expansion
    /// holds one: it has no runtime form.
    Scope(crate::sema::ScopeId),
    Void,
}

/// The bytes of an aggregate constant, with the pointers inside it as relocations.
#[derive(Clone, Debug, PartialEq)]
pub struct Aggregate {
    pub bytes: Vec<u8>,
    pub relocs: Vec<Reloc>,
}

/// The largest compile-time value the compiler builds in memory (a constant, a global's
/// initializer, a default struct image). Types may be far larger (`types::MAX_SIZE`): this
/// bound keeps an initializer of such a type a diagnostic instead of an allocation failure.
pub const MAX_IMAGE: u64 = 1 << 32;

impl Aggregate {
    /// `size` zero bytes with no relocations, or an error at `span` past `MAX_IMAGE`.
    pub fn zeroed(size: u64, span: crate::source::Span) -> super::Result<Aggregate> {
        if size > MAX_IMAGE {
            return super::err(
                Code::CompileTimeValueUnreadable,
                span,
                format!(
                    "a compile-time value of {size} bytes is too large (the limit is {MAX_IMAGE} bytes)"
                ),
            );
        }

        Ok(Aggregate {
            bytes: vec![0; size as usize],
            relocs: Vec::new(),
        })
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        use Value::{Bool, Bytes, Code, Float, Int, Null, Proc, Scope, String, Type, Void};

        match (self, other) {
            (Int(a), Int(b)) => a == b,
            (Float(a, ar), Float(b, br)) => a.to_bits() == b.to_bits() && ar == br,
            (Bool(a), Bool(b)) => a == b,
            (String(a), String(b)) => a == b,
            (Type(a), Type(b)) => a == b,
            (Null, Null) | (Void, Void) => true,
            (Proc(a), Proc(b)) => a == b,
            (Bytes(a), Bytes(b)) => a == b,
            (Code(a), Code(b)) => a == b,
            (Scope(a), Scope(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Value {
}

impl std::hash::Hash for Value {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);

        match self {
            Value::Int(v) => v.hash(state),
            Value::Float(v, required) => {
                v.to_bits().hash(state);
                required.hash(state);
            }
            Value::Bool(v) => v.hash(state),
            Value::String(v) => v.hash(state),
            Value::Type(v) => v.hash(state),
            Value::Proc(v) => v.hash(state),
            Value::Bytes(v) => {
                v.bytes.hash(state);
                v.relocs.hash(state);
            }
            Value::Code(v) => v.hash(state),
            Value::Scope(v) => v.hash(state),
            Value::Null | Value::Void => {}
        }
    }
}

impl Value {
    /// Returns a float with no `float64` requirement.
    pub fn float(value: f64) -> Value {
        Value::Float(value, crate::lexer::FloatLiteralPrecision::default())
    }

    /// Returns whether this is a float that must stay `float64` (see the second field of `Value::Float`).
    pub fn requires_float64(&self) -> bool {
        matches!(self, Value::Float(_, precision) if *precision == crate::lexer::FloatLiteralPrecision::Float64)
    }

    /// Whether the constant holds as a condition, as the same value would at run time. `None` for a
    /// kind a condition cannot read, or whose truth is not in the value alone.
    pub fn truth(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            Value::Int(i) => Some(*i != 0),
            Value::Float(x, _) => Some(*x != 0.0),
            Value::String(s) => Some(!s.is_empty()),
            Value::Null => Some(false),
            _ => None,
        }
    }

    /// Returns the integer, or a bool as 0 or 1. Any other kind gives `None`.
    pub fn as_int(&self) -> Option<i128> {
        match self {
            Value::Int(v) => Some(*v),
            Value::Bool(b) => Some(*b as i128),
            _ => None,
        }
    }

    /// Returns the type of a `Value::Type`; any other kind gives `None`.
    pub fn as_type(&self) -> Option<TypeId> {
        match self {
            Value::Type(t) => Some(*t),
            _ => None,
        }
    }

    /// The value as a polymorph argument in a type's name; `short` cuts a long string down.
    pub fn render(&self, types: &Types, short: bool) -> String {
        match self {
            Value::String(s) if short && s.len() > SHORT_STRING_LIMIT => {
                let text = String::from_utf8_lossy(s);
                let mut end = SHORT_STRING_KEEP;

                while !text.is_char_boundary(end) {
                    end -= 1;
                }

                format!("\"{}…\"", text[..end].escape_debug())
            }
            Value::String(s) if short => {
                format!("\"{}\"", String::from_utf8_lossy(s).escape_debug())
            }
            Value::Int(v) => v.to_string(),
            Value::Float(v, _) => format!("{v}"),
            Value::Bool(v) => v.to_string(),
            Value::String(s) => format!("\"{}\"", String::from_utf8_lossy(s)),
            Value::Type(t) if short => types.name(*t),
            Value::Type(t) => types.full_name(*t),
            Value::Null => "null".into(),
            Value::Proc(p) => types
                .proc_names
                .get(p)
                .map_or_else(|| "proc".into(), ToString::to_string),
            Value::Bytes(_) => "{...}".into(),
            Value::Code(_) => "#code".into(),
            Value::Scope(_) => "scope".into(),
            Value::Void => "void".into(),
        }
    }
}

/// A string polymorph argument longer than this many bytes is cut short in [`Types::name`].
const SHORT_STRING_LIMIT: usize = 40;

/// How many bytes of a cut string stay.
const SHORT_STRING_KEEP: usize = 24;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fxhash::HashSet;
    use crate::ir::{ForeignId, FuncId, GlobalId, RelocTarget};

    #[test]
    fn aggregate_identity_includes_every_relocation_component() {
        let base = Reloc {
            offset: 0,
            target: RelocTarget::Global(GlobalId(1)),
            addend: 0,
        };
        let relocations = [
            base.clone(),
            Reloc {
                target: RelocTarget::Global(GlobalId(2)),
                ..base.clone()
            },
            Reloc {
                target: RelocTarget::Func(FuncId(1)),
                ..base.clone()
            },
            Reloc {
                target: RelocTarget::Foreign(ForeignId(1)),
                ..base.clone()
            },
            Reloc {
                offset: 8,
                ..base.clone()
            },
            Reloc {
                addend: 1,
                ..base
            },
        ];
        let values: Vec<Value> = relocations
            .into_iter()
            .map(|r| {
                Value::Bytes(Arc::new(Aggregate {
                    bytes: vec![0; 16],
                    relocs: vec![r],
                }))
            })
            .collect();

        for (i, a) in values.iter().enumerate() {
            assert_eq!(a, &a.clone());

            for b in &values[i + 1..] {
                assert_ne!(a, b);
            }
        }

        let keys: HashSet<_> = values.iter().chain(values.iter()).cloned().collect();

        assert_eq!(keys.len(), values.len());
    }
}
