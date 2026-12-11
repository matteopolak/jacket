//! `#from`: the types whose values a distinct type takes as its own bits.
//!
//! `Size :: #type,isa s32 #from(s32, u32);` lets a `u32` (or an `s32`) stand wherever a `Size` is
//! expected, as the same bits and with no conversion, and so a `*u32` where a `*Size` is
//! expected and a `[] u32` where a `[] Size` is. The listed types are integers of the base's
//! size; the relation goes one way only, into the distinct type.
use crate::diagnostics::Code;
use crate::sema::ast::TypeModifier;
use crate::sema::lower::Operand;
use crate::sema::{Compiler, Result, Span, TypeId, Value, err};
use crate::types::TypeKind;

impl Compiler {
    /// Check the types a `#type` directive lists in `#from`, and return them.
    pub(in crate::sema) fn distinct_from_types(
        &self,
        modifier: TypeModifier,
        base: TypeId,
        from: &[(TypeId, Span)],
    ) -> Result<Vec<TypeId>> {
        let Some(&(_, first)) = from.first() else {
            return Ok(Vec::new());
        };

        if modifier == TypeModifier::Plain {
            return err(
                Code::DistinctFrom,
                first,
                "`#from` needs a distinct type: write `#type,distinct` or `#type,isa`",
            );
        }

        let types = &self.ty.types;
        let Some((bits, _)) = types.int_info(base) else {
            return err(
                Code::DistinctFrom,
                first,
                format!(
                    "`#from` needs an integer base, and `{}` is not one",
                    types.name(base)
                ),
            );
        };

        from.iter()
            .map(|&(ty, span)| match types.int_info(ty) {
                Some((b, _)) if b == bits => Ok(ty),
                _ => err(
                    Code::DistinctFrom,
                    span,
                    format!(
                        "`#from` takes integers of the size of `{}`, and `{}` is not one",
                        types.name(base),
                        types.name(ty)
                    ),
                ),
            })
            .collect()
    }

    /// Whether a value of `from` is a value of `to` as it is: `to` lists `from` in `#from`, or
    /// both are pointers or arrays of the same shape whose elements are so related.
    pub(in crate::sema) fn same_bits(&self, from: TypeId, to: TypeId) -> bool {
        if from == to {
            return true;
        }

        let types = &self.ty.types;

        match (types.kind(from), types.kind(to)) {
            (_, TypeKind::Distinct(d)) => types.distincts[d.0 as usize].from.contains(&from),
            (TypeKind::Pointer(f), TypeKind::Pointer(t)) => self.same_bits(*f, *t),
            (
                TypeKind::Array {
                    elem: fe,
                    kind: fk,
                },
                TypeKind::Array {
                    elem: te,
                    kind: tk,
                },
            ) if fk == tk => self.same_bits(*fe, *te),
            _ => false,
        }
    }
}

impl Compiler {
    /// `op` as a value of `to`, which `same_bits` relates it to: the same value or place, typed
    /// `to`. A constant integer keeps its bits in `to`'s width and signedness.
    pub(super) fn retype_same_bits(&self, op: Operand, to: TypeId) -> Operand {
        match op {
            Operand::Value {
                val, ..
            } => Operand::Value {
                ty: to,
                val,
            },
            Operand::Place {
                addr, ..
            } => Operand::Place {
                ty: to,
                addr,
            },
            Operand::Const {
                value,
                untyped,
                origin,
                ..
            } => {
                let value = match (value, self.ty.types.int_info(to)) {
                    (Value::Int(i), Some((bits, signed))) => Value::Int(wrap_int(i, bits, signed)),
                    (value, _) => value,
                };

                Operand::Const {
                    ty: to,
                    value,
                    untyped,
                    origin,
                }
            }
            other => other,
        }
    }
}

/// `i` read back as an integer of `bits` bits.
fn wrap_int(i: i128, bits: u8, signed: bool) -> i128 {
    if bits >= 128 {
        return i;
    }

    let mask = (1i128 << bits) - 1;
    let low = i & mask;

    if signed && (low >> (bits - 1)) & 1 == 1 {
        low - (1i128 << bits)
    } else {
        low
    }
}
