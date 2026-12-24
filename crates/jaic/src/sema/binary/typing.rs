//! Literal fitting and the type a binary expression takes.
use super::{is_comparison, is_shift};
use crate::ast::{BinOp, Expr};
use crate::diagnostics::Code;
use crate::int_arith::wrap;
use crate::sema::TypeState;
use crate::sema::convert::{Site, Wrap, int_constant_fits, wrap_suggestion};
use crate::sema::lower::{Operand, Origin};
use crate::sema::{Compiler, Diagnostic, Result, Span, TypeId, Value};
use crate::types::TypeKind;

impl Compiler {
    pub(in crate::sema) fn binary_operand_type(
        &mut self,
        lhs: &Operand,
        rhs: &Operand,
        expected: Option<TypeId>,
        op: BinOp,
        operands: (&Expr, &Expr),
        span: Span,
    ) -> Result<TypeId> {
        let lu = matches!(
            lhs,
            Operand::Const {
                untyped: true,
                ..
            }
        );
        let ru = matches!(
            rhs,
            Operand::Const {
                untyped: true,
                ..
            }
        );
        let is_shift = is_shift(op);
        let (lt, rt) = (lhs.ty(), rhs.ty());
        let patterns = (lhs.bit_pattern(), rhs.bit_pattern());

        if is_shift {
            if lu {
                return Ok(expected
                    .filter(|&e| self.ty.types.is_integer(e))
                    .unwrap_or(TypeId::S64));
            }

            return Ok(lt);
        }

        match (lu, ru) {
            (true, true) => {
                let lf = matches!(
                    lhs,
                    Operand::Const {
                        value: Value::Float(_, _),
                        ..
                    }
                );
                let rf = matches!(
                    rhs,
                    Operand::Const {
                        value: Value::Float(_, _),
                        ..
                    }
                );

                if lt == TypeId::NULL || rt == TypeId::NULL {
                    return Ok(TypeId::VOID_PTR);
                }

                Ok(if lf || rf {
                    let natural = if [lhs, rhs].iter().any(|o| {
                        o.const_value()
                            .is_some_and(|v| self.ty.default_untyped(o.ty(), &v) == TypeId::F64)
                    }) {
                        TypeId::F64
                    } else {
                        TypeId::F32
                    };

                    expected
                        .filter(|&e| self.ty.types.is_float(e))
                        .unwrap_or(natural)
                } else {
                    expected
                        .filter(|&e| self.ty.types.is_integer(e) || self.ty.types.is_float(e))
                        .unwrap_or(TypeId::S64)
                })
            }
            (true, false) => Ok(self.ty.literal_meets_in(op, lhs, rt, patterns.0)),
            (false, true) => Ok(self.ty.literal_meets_in(op, rhs, lt, patterns.1)),
            (false, false) => {
                if lt == rt {
                    return Ok(lt);
                }

                // Widening within the same class.
                if self.implicit_cost(rt, false, lt).is_some() {
                    return Ok(lt);
                }

                if self.implicit_cost(lt, false, rt).is_some() {
                    return Ok(rt);
                }

                // An integer meeting a float becomes that float, in a comparison as in arithmetic.
                let types = &self.ty.types;
                let float = |t| types.is_float(t) || types.wide_float(t).is_some();
                let integer = |t| types.is_integer(t) || types.wide_int(t).is_some();
                let mixed = (float(lt) && integer(rt)) || (integer(lt) && float(rt));

                if mixed {
                    return Ok(if float(lt) {
                        lt
                    } else {
                        rt
                    });
                }

                let (li, ri) = (self.ty.types.int_info(lt), self.ty.types.int_info(rt));

                if let (Some((lb, _)), Some((rb, _))) = (li, ri) {
                    // Mixed signedness: Jai requires a cast, but comparisons with
                    // literals are common; pick the wider type.
                    return Ok(if lb >= rb {
                        lt
                    } else {
                        rt
                    });
                }

                // A procedure value meets a `*void` as an address (`proc == get_caller_address()`).
                let is_proc = |c: &Self, t| matches!(c.ty.types.kind(t), TypeKind::Proc(_));

                if (is_proc(self, lt) && rt == TypeId::VOID_PTR)
                    || (is_proc(self, rt) && lt == TypeId::VOID_PTR)
                {
                    return Ok(TypeId::VOID_PTR);
                }

                let mut d = Diagnostic::new(
                    Code::BinaryTypeMismatch,
                    span,
                    format!(
                        "type mismatch: `{}` and `{}` cannot be combined",
                        self.ty.types.name(lt),
                        self.ty.types.name(rt)
                    ),
                );

                d = self.with_declaration_notes(d, (lt, "left operand"), (rt, "right operand"));
                // `c * "2"`: a one-character string where a character code was meant (`+` and `-`
                // take it as the byte).
                let one_char = |o: &Operand| match o {
                    Operand::Const {
                        value: Value::String(s),
                        ..
                    } if s.len() == 1 => Some(s[0] as char),
                    _ => None,
                };
                let (int_side, text) = match (one_char(lhs), one_char(rhs)) {
                    (_, Some(c)) => (lt, Some(c)),
                    (Some(c), _) => (rt, Some(c)),
                    _ => (lt, None),
                };

                if let Some(c) = text
                    && self.ty.types.is_integer(int_side)
                {
                    d = d.with_help(format!(
                        "`\"{c}\"` is a string; for the character's code write `#char \"{c}\"`"
                    ));
                } else if let Some((side, to)) = self.binary_cast_side(lt, rt) {
                    let at = Site::from([operands.0, operands.1][side]);
                    let to_name = self.ty.types.name(to);
                    let title = format!(
                        "convert the {} operand with `cast({to_name})`",
                        ["left", "right"][side]
                    );
                    let wrap = Wrap::cast(to_name);

                    d = match wrap_suggestion(&self.src.sources, title.clone(), at, &wrap) {
                        Some(suggestion) => d.with_suggestion(suggestion),
                        None => d.with_help(title),
                    };
                }

                Err(Box::new(d))
            }
        }
    }
}

impl Compiler {
    /// Which operand of a number-like pair (integer, float, bool or enum) converts to the
    /// other's type: the side to cast (0 left, 1 right) and the type to cast it to. A float
    /// wins over an integer, a wider integer over a narrower, an integer over a `bool`.
    fn binary_cast_side(&self, lt: TypeId, rt: TypeId) -> Option<(usize, TypeId)> {
        let types = &self.ty.types;
        let number = |t| types.is_integer(t) || types.is_float(t) || types.repr(t) == TypeId::BOOL;

        if !number(lt) || !number(rt) {
            return None;
        }

        let rank = |t| {
            if types.is_float(t) {
                (3, 0)
            } else if types.repr(t) == TypeId::BOOL {
                (0, 0)
            } else {
                (2, types.int_info(t).map_or(0, |(bits, _)| bits))
            }
        };

        // The side with the lower rank is converted; the left one when equal.
        Some(if rank(rt) > rank(lt) {
            (0, rt)
        } else {
            (1, lt)
        })
    }
}

impl TypeState {
    /// The type a program sees for a value of type `ty`: a bare `null` is a `*void`.
    pub(in crate::sema) fn written_type(&self, ty: TypeId) -> TypeId {
        if ty == TypeId::NULL {
            TypeId::VOID_PTR
        } else {
            ty
        }
    }

    /// The type two untyped integer constants take together when one has a type of its own
    /// ([`Operand::has_own_type`]); `None` when neither does, or one is not an integer.
    ///
    /// A literal takes the other's type, as it does a variable's (`literal_meets`). Two types of
    /// their own meet in the wider one, the first when they are as wide.
    pub(in crate::sema) fn join_untyped(&self, a: &Operand, b: &Operand) -> Option<TypeId> {
        let int = |o: &Operand| {
            matches!(
                o,
                Operand::Const {
                    value: Value::Int(_),
                    untyped: true,
                    ..
                }
            ) && self.types.int_info(o.ty()).is_some()
        };

        if !int(a) || !int(b) {
            return None;
        }

        match (a.has_own_type(), b.has_own_type()) {
            (false, false) => None,
            (true, false) => Some(self.literal_meets(b, a.ty(), b.bit_pattern())),
            (false, true) => Some(self.literal_meets(a, b.ty(), a.bit_pattern())),
            (true, true) => {
                let bits = |t| self.types.int_info(t).map_or(0, |(bits, _)| bits);

                Some(if bits(b.ty()) > bits(a.ty()) {
                    b.ty()
                } else {
                    a.ty()
                })
            }
        }
    }

    /// The type of the untyped constant `result`, computed from constants that joined to `ty`:
    /// `s64` when `ty` does not hold it (`100 + N`, where `N` is a computed `u8` of 200).
    pub(in crate::sema) fn wide_enough(&self, ty: TypeId, result: i128) -> TypeId {
        match self.types.int_info(ty) {
            Some((bits, signed))
                if bits < 64
                    && !int_constant_fits(result, bits, signed, false)
                    && int_constant_fits(result, 64, true, false) =>
            {
                TypeId::S64
            }
            _ => ty,
        }
    }

    /// `literal_meets` for an operand of `op`: a comparison, whose result is not of the
    /// operands' type, takes a complement at the other side's width (`x == ~0`).
    fn literal_meets_in(&self, op: BinOp, lit: &Operand, ty: TypeId, bit_pattern: bool) -> TypeId {
        if is_comparison(op)
            && lit.is_complement()
            && let Some(Value::Int(v)) = lit.const_value()
            && let Some((bits, signed)) = self.types.int_info(ty)
            && crate::sema::convert::complement_in(v, bits, signed).is_some()
        {
            return ty;
        }

        self.literal_meets(lit, ty, bit_pattern)
    }

    /// The type an untyped literal takes next to a typed operand: the operand's
    /// type, or a 64-bit integer when the literal does not fit (`small + -1` and
    /// `small == -1` with a `u8` work in `s64`). A hex, binary or `~` literal
    /// (`bit_pattern`) may still fill the operand's bits.
    pub(in crate::sema) fn literal_meets(
        &self,
        lit: &Operand,
        ty: TypeId,
        bit_pattern: bool,
    ) -> TypeId {
        let seen = self.seen_by(lit.clone(), ty);

        if let Operand::Const {
            value: Value::Int(v),
            ..
        } = &seen
            && let Some((bits, signed)) = self.types.int_info(ty)
            && !crate::sema::convert::int_constant_fits(*v, bits, signed, bit_pattern)
            && !(bit_pattern && crate::sema::convert::int_fits(*v, bits, signed))
            && !matches!(self.types.kind(ty), TypeKind::Enum(_))
        {
            return if crate::sema::convert::int_fits(*v, 64, true) {
                TypeId::S64
            } else {
                TypeId::U64
            };
        }

        // A `float32` operand meeting a float literal with more digits than `float32` keeps
        // (`x + 0.1591549431`) widens the operation to `float64`.
        if let Operand::Const {
            value,
            untyped: true,
            ..
        } = lit
            && value.requires_float64()
            && self.types.repr(ty) == TypeId::F32
        {
            return TypeId::F64;
        }

        ty
    }

    /// An untyped integer literal operand of integer type `ty`, wrapped to `ty`'s bits when
    /// it only fits as a bit pattern.
    pub(in crate::sema) fn literal_as_bits(&self, op: Operand, ty: TypeId) -> Operand {
        match self.seen_by(op, ty) {
            Operand::Const {
                value: Value::Int(v),
                untyped: true,
                origin,
                ..
            } if !matches!(self.types.kind(ty), TypeKind::Enum(_))
                && let Some((bits, signed)) = self.types.int_info(ty)
                && bits <= 64
                && (crate::sema::convert::int_fits(v, bits, signed)
                    || origin.is_complement()
                        && crate::sema::convert::complement_in(v, bits, signed).is_some()) =>
            {
                Operand::Const {
                    ty,
                    value: Value::Int(wrap(v, bits, signed)),
                    untyped: false,
                    origin: Origin::Computed,
                }
            }
            op => op,
        }
    }

    pub(in crate::sema) fn shift_amount_type(&self, rhs: &Operand, lhs_ty: TypeId) -> TypeId {
        match rhs {
            Operand::Const {
                untyped: true, ..
            } => lhs_ty,
            other => {
                let t = other.ty();

                if self.types.is_integer(t) {
                    t
                } else {
                    lhs_ty
                }
            }
        }
    }
}
