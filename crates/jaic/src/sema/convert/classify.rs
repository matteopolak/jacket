//! Which implicit conversion takes a value of one type to another, decided once.
//!
//! [`Compiler::classify`] is the only place that looks at a pair of types and says how (or
//! whether) one converts to the other. Overload ranking reads [`Conversion::cost`], `coerce`
//! emits the code for the variant, and the constant conversions ask whether one exists, so a
//! new conversion is written here and nowhere else.
use super::{BORROW_VIEW, EXACT, INT_TO_FLOAT, LITERAL, POINTER, SUBTYPE, TO_ANY, WIDEN};
use crate::sema::{Compiler, TypeId};
use crate::types::{ArrayKind, TypeKind};

/// What is known of the operand besides its type.
#[derive(Clone, Copy, Default, Debug)]
pub(in crate::sema) struct Facts {
    /// An untyped literal: it converts between numeric types freely.
    pub(in crate::sema) untyped: bool,
    /// The operand is an argument of a call: `*Struct` is dereferenced for a `Struct` parameter
    /// and ranks as a subtype.
    pub(in crate::sema) argument: bool,
}

impl Facts {
    pub(in crate::sema) fn value(untyped: bool) -> Facts {
        Facts {
            untyped,
            argument: false,
        }
    }

    pub(in crate::sema) fn argument(untyped: bool) -> Facts {
        Facts {
            untyped,
            argument: true,
        }
    }
}

/// An implicit conversion between two types.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(in crate::sema) enum Conversion {
    /// The same type.
    Exact,
    /// `to` lists `from` in `#from`: the same bits, retyped.
    SameBits,
    /// One side is an editor sketch's stand-in: anything converts.
    StandIn,
    /// Boxing into `Any`.
    Any,
    /// A `null` literal to a pointer, procedure or `Type`.
    Null,
    /// An integer literal to an integer type, or a floating literal to a floating one
    /// (`to_f64`: the target is `float64`, which a literal ranks after `float32`).
    Literal {
        to_f64: bool,
    },
    /// An integer literal to a floating type.
    IntLiteralToFloat {
        to_f64: bool,
    },
    /// A wider integer of the same signedness, an unsigned one to a wider signed one,
    /// `float32` to `float64`, and the loose enum or integer a loose enum stands for.
    Widen,
    /// An integer every value of which a float holds.
    IntToFloat,
    /// A 128-bit integer or `float16`, `float128`, `long double` value, or a literal for one
    /// (`literal`: after the narrower types, so an `s64` overload wins over `s128` for `f(1)`).
    WideLiteral,
    /// To or from `*void`, and `*void` as a procedure pointer.
    VoidPointer,
    /// `*[..] T` to `*[] T`, `[N] T` and `[..] T` to `[] T`: the view of the same elements.
    View,
    /// `*Derived` to `*Base`, through `#as` and `using` members.
    PointerSubtype,
    /// `*Wrapper` to the pointer type of its `#as` member.
    PointerMember,
    /// `*Wrapper` to a base of what its `#as` pointer member points to.
    PointerMemberBase,
    /// `Derived` to its `#as` or `using` member.
    StructSubtype,
    /// `*Thing` to `Thing` (structs only), or to any of its `#as` members.
    Deref,
    /// `*Thing` to a by-value `Thing` parameter of a call.
    ArgumentDeref,
    /// A view borrowed as a resizable array.
    BorrowView,
    /// A fixed array decays to a pointer to its first element.
    Decay,
    /// A distinct type that inherits (`isa`) converts as its base does, one step worse.
    Distinct(Box<Conversion>),
    /// Identical procedure types.
    Proc,
}

impl Conversion {
    /// The rank among overloads. Lower is better.
    pub(in crate::sema) fn cost(&self) -> u32 {
        match self {
            Conversion::Exact | Conversion::Proc => EXACT,
            Conversion::SameBits => WIDEN + 1,
            Conversion::StandIn | Conversion::Any => TO_ANY,
            Conversion::Null => LITERAL,
            Conversion::Literal {
                to_f64,
            } => LITERAL + u32::from(*to_f64),
            Conversion::IntLiteralToFloat {
                to_f64,
            } => WIDEN + u32::from(*to_f64),
            Conversion::Widen => WIDEN,
            Conversion::IntToFloat | Conversion::Decay => INT_TO_FLOAT,
            Conversion::WideLiteral => LITERAL + 1,
            Conversion::VoidPointer | Conversion::View => POINTER,
            Conversion::PointerSubtype | Conversion::StructSubtype | Conversion::ArgumentDeref => {
                SUBTYPE
            }
            Conversion::PointerMember | Conversion::Deref => SUBTYPE + 1,
            Conversion::PointerMemberBase => SUBTYPE + 2,
            Conversion::BorrowView => BORROW_VIEW,
            Conversion::Distinct(base) => base.cost() + 1,
        }
    }
}

impl Compiler {
    /// How a value of `from`, with `facts` known of it, converts implicitly to `to`; `None` when
    /// it does not.
    pub(in crate::sema) fn classify(
        &mut self,
        from: TypeId,
        facts: Facts,
        to: TypeId,
    ) -> Option<Conversion> {
        let untyped = facts.untyped;

        if facts.argument && self.ty.auto_deref_arg(from, to) {
            return Some(Conversion::ArgumentDeref);
        }

        if from == to {
            return Some(Conversion::Exact);
        }

        // A type that `#from` lists is the distinct type's own bits: ranked after widening, so an
        // overload that takes the listed type itself still wins.
        if !untyped && self.same_bits(from, to) {
            return Some(Conversion::SameBits);
        }

        if self.is_stand_in(from) || self.is_stand_in(to) {
            return Some(Conversion::StandIn);
        }

        // A `void` variable boxes too; a call without a value is rejected by the caller.
        if to == TypeId::ANY && from != TypeId::COMPILE_TIME {
            return Some(Conversion::Any);
        }

        if self.ty.types.is_wide(from) || self.ty.types.is_wide(to) {
            return self.wide_conversion(from, untyped, to);
        }

        let fk = self.ty.types.kind(from).clone();
        let tk = self.ty.types.kind(to).clone();

        if untyped {
            let tr = self.ty.types.repr(to);

            if from == TypeId::NULL {
                return matches!(
                    self.ty.types.kind(tr),
                    TypeKind::Pointer(_) | TypeKind::Proc(_) | TypeKind::Type
                )
                .then_some(Conversion::Null);
            }

            // Between float overloads a literal prefers float32 (`log(2)` is `log(float32)`).
            let to_f64 = self.ty.types.repr(to) == TypeId::F64;

            if self.ty.types.is_integer(from) {
                if self.ty.types.is_integer(to) {
                    return Some(Conversion::Literal {
                        to_f64: false,
                    });
                }

                // An integer literal is closer to an integer parameter than to a float one.
                if self.ty.types.is_float(to) {
                    return Some(Conversion::IntLiteralToFloat {
                        to_f64,
                    });
                }

                return None;
            }

            if self.ty.types.is_float(from) {
                return self.ty.types.is_float(to).then_some(Conversion::Literal {
                    to_f64,
                });
            }
        }

        match (&fk, &tk) {
            (
                TypeKind::Int {
                    bits: fb,
                    signed: fs,
                },
                TypeKind::Int {
                    bits: tb,
                    signed: ts,
                },
            ) => ((fs == ts && tb >= fb) || (!fs && *ts && tb > fb)).then_some(Conversion::Widen),
            (
                TypeKind::Float {
                    bits: 32,
                },
                TypeKind::Float {
                    bits: 64,
                },
            ) => Some(Conversion::Widen),
            // Integers convert to a float only when every value is exactly representable.
            (
                TypeKind::Int {
                    bits: fb, ..
                },
                TypeKind::Float {
                    bits: tb,
                },
            ) if *fb
                <= if *tb == 64 {
                    32
                } else {
                    16
                } =>
            {
                Some(Conversion::IntToFloat)
            }
            (TypeKind::Pointer(_), TypeKind::Pointer(t)) if *t == TypeId::VOID => {
                Some(Conversion::VoidPointer)
            }
            (TypeKind::Pointer(f), TypeKind::Pointer(_)) if *f == TypeId::VOID => {
                Some(Conversion::VoidPointer)
            }
            // A procedure value is an address, as a procedure's name is.
            (TypeKind::Proc(_), TypeKind::Pointer(t)) if *t == TypeId::VOID => {
                Some(Conversion::VoidPointer)
            }
            // A `*void` holding an address (a looked-up `WNDPROC`) is a procedure pointer too.
            (TypeKind::Pointer(f), TypeKind::Proc(_)) if *f == TypeId::VOID => {
                Some(Conversion::VoidPointer)
            }
            (TypeKind::Pointer(f), TypeKind::Pointer(t)) => {
                // `*[..] T` → `*[] T`: a resizable array starts with its view.
                if let (
                    TypeKind::Array {
                        elem: fe,
                        kind: ArrayKind::Resizable,
                    },
                    TypeKind::Array {
                        elem: te,
                        kind: ArrayKind::View,
                    },
                ) = (self.ty.types.kind(*f), self.ty.types.kind(*t))
                    && fe == te
                {
                    return Some(Conversion::View);
                }

                // *Derived → *Base through `#as` and `using` members.
                if self.as_offset(*f, *t).is_some() {
                    return Some(Conversion::PointerSubtype);
                }

                // `*Wrapper` → the pointer type of its `#as` member (`#as handle: VkDevice`).
                if self.as_offset(*f, to).is_some() {
                    return Some(Conversion::PointerMember);
                }

                // `*Wrapper` → a base of what its `#as` pointer member points to.
                self.as_pointer_member(*f, *t)
                    .map(|_| Conversion::PointerMemberBase)
            }
            (TypeKind::Null, TypeKind::Pointer(_) | TypeKind::Proc(_)) => Some(Conversion::Null),
            // `E.loose` and `E` convert to each other (a node's `operator_type` passed as
            // `Operator_Type`).
            (TypeKind::Enum(a), TypeKind::Enum(b))
                if self.ty.types.enums[a.0 as usize].loose_of == Some(to)
                    || self.ty.types.enums[b.0 as usize].loose_of == Some(from) =>
            {
                Some(Conversion::Widen)
            }
            // Loose enums are integer-compatible.
            (
                TypeKind::Enum(_),
                TypeKind::Int {
                    ..
                },
            ) if self.ty.types.is_loose_enum(from) => Some(Conversion::Widen),
            (
                TypeKind::Int {
                    ..
                },
                TypeKind::Enum(_),
            ) if self.ty.types.is_loose_enum(to) => Some(Conversion::Widen),
            (
                TypeKind::Array {
                    elem: fe,
                    kind: ArrayKind::Fixed(_) | ArrayKind::Resizable,
                },
                TypeKind::Array {
                    elem: te,
                    kind: ArrayKind::View,
                },
            ) if fe == te || self.same_bits(*fe, *te) => Some(Conversion::View),
            // A view borrows as a resizable array: the same data and count, no capacity.
            (
                TypeKind::Array {
                    elem: fe,
                    kind: ArrayKind::View,
                },
                TypeKind::Array {
                    elem: te,
                    kind: ArrayKind::Resizable,
                },
            ) if fe == te => Some(Conversion::BorrowView),
            // A fixed array decays to a pointer to its first element (`to_string(props.name)` on a
            // C `char[256]` field); ranked below view conversions but above boxing into `Any`.
            (
                TypeKind::Array {
                    elem: fe,
                    kind: ArrayKind::Fixed(_),
                },
                TypeKind::Pointer(te),
            ) if fe == te => Some(Conversion::Decay),
            (TypeKind::Distinct(d), _) if self.ty.types.distincts[d.0 as usize].isa => {
                let base = self.ty.types.distincts[d.0 as usize].base;

                self.classify(base, Facts::value(false), to)
                    .map(|c| Conversion::Distinct(Box::new(c)))
            }
            (TypeKind::Struct(_), _) => self.as_offset(from, to).map(|_| Conversion::StructSubtype),
            // Auto-dereference: `*Thing` → `Thing` (structs only), and `*Thing` → the type of
            // any of its `#as` members.
            (TypeKind::Pointer(f), _) => {
                let f = *f;

                if f == to && matches!(tk, TypeKind::Struct(_)) {
                    return Some(Conversion::Deref);
                }

                self.as_offset(f, to).map(|_| Conversion::Deref)
            }
            (TypeKind::Proc(a), TypeKind::Proc(b)) => (a == b).then_some(Conversion::Proc),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        BORROW_VIEW, EXACT, INT_TO_FLOAT, LITERAL, POINTER, SUBTYPE, TO_ANY, WIDEN,
    };
    use super::Conversion::*;

    /// The ranks overload resolution has always used, one per conversion.
    #[test]
    fn each_conversion_ranks_as_before() {
        let ranks = [
            (Exact, EXACT),
            (Proc, EXACT),
            (
                Literal {
                    to_f64: false,
                },
                LITERAL,
            ),
            (
                Literal {
                    to_f64: true,
                },
                LITERAL + 1,
            ),
            (Null, LITERAL),
            (
                IntLiteralToFloat {
                    to_f64: false,
                },
                WIDEN,
            ),
            (
                IntLiteralToFloat {
                    to_f64: true,
                },
                WIDEN + 1,
            ),
            (Widen, WIDEN),
            (SameBits, WIDEN + 1),
            (VoidPointer, POINTER),
            (View, POINTER),
            (PointerSubtype, SUBTYPE),
            (StructSubtype, SUBTYPE),
            (ArgumentDeref, SUBTYPE),
            (Deref, SUBTYPE + 1),
            (PointerMember, SUBTYPE + 1),
            (PointerMemberBase, SUBTYPE + 2),
            (IntToFloat, INT_TO_FLOAT),
            (Decay, INT_TO_FLOAT),
            (WideLiteral, LITERAL + 1),
            (Any, TO_ANY),
            (StandIn, TO_ANY),
            (BorrowView, BORROW_VIEW),
            (Distinct(Box::new(Widen)), WIDEN + 1),
        ];

        for (conversion, rank) in ranks {
            assert_eq!(conversion.cost(), rank, "{conversion:?}");
        }
    }

    /// A distinct type that inherits converts as its base does, one step worse.
    #[test]
    fn a_distinct_conversion_costs_one_more_than_its_base() {
        assert_eq!(Distinct(Box::new(Exact)).cost(), EXACT + 1);
        assert_eq!(
            Distinct(Box::new(Distinct(Box::new(Deref)))).cost(),
            SUBTYPE + 3
        );
    }
}
