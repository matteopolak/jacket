//! Checked and explicit casts.
use super::wrap::Site;
use super::{complement_in, int_constant_fits, int_to_float};
use crate::diagnostics::Code;
use crate::ir::{Builder, ConvOp, Ty};
use crate::sema::binary::high_bit;
use crate::sema::calls::Wanted;
use crate::sema::expr::unary::report_failed_check;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::{Compiler, Diagnostic, Result, Span, TypeId, Value, ast, ir};
use crate::source::{Applicability, Suggestion};
use crate::types::{ArrayKind, TypeKind};

/// A range check of an integer about to be cast.
#[derive(Clone, Copy)]
struct CastCheck {
    /// The register type of the value.
    t: Ty,
    /// The bits, in the value's type, of the target's least and greatest values, where the
    /// value can be beyond them.
    low: Option<u64>,
    high: Option<u64>,
    /// Whether the value is signed.
    signed: bool,
    /// What the report says the cast was (`ir::cast_check_code`).
    code: u64,
    fatal: bool,
}

impl CastCheck {
    fn emit(self, b: &mut Builder, x: ir::Val) {
        let t = self.t;
        let low = self.low.map(|min| {
            let min = b.iconst(t, min);

            b.cmp(ir::CmpOp::SLt, t, x, min)
        });
        let high = self.high.map(|max| {
            let max = b.iconst(t, max);
            let over = if self.signed {
                ir::CmpOp::SGt
            } else {
                ir::CmpOp::UGt
            };

            b.cmp(over, t, x, max)
        });
        let bad = match (low, high) {
            (Some(low), Some(high)) => b.bin(ir::BinOp::Or, Ty::I8, low, high),
            (Some(bad), None) | (None, Some(bad)) => bad,
            (None, None) => return,
        };
        let fail = b.new_block();
        let cont = b.new_block();

        b.check_branch(bad, fail, cont, ir::CheckKind::Cast);
        b.switch_to(fail);
        let value = if t == Ty::I64 {
            x
        } else {
            let widen = if self.signed {
                ConvOp::SExt
            } else {
                ConvOp::ZExt
            };

            b.conv(widen, t, Ty::I64, x)
        };
        let code = b.iconst(Ty::I64, self.code);

        report_failed_check(b, ir::CheckReason::CastOverflow, (value, code), self.fatal);

        // A warning goes on; a fatal failure stops here.
        if self.fatal {
            b.terminate(ir::Term::Unreachable);
        } else {
            b.jump(cont);
        }

        b.switch_to(cont);
    }
}

impl Compiler {
    /// `Build_Options.cast_bounds_check`: before `cast(T) x` (or `xx x`) of a runtime integer,
    /// check that the value fits `T`. That covers narrowing and every change of sign:
    /// `cast(u64)` of a negative `s8` and `cast(s64)` of a `u64` above `S64_MAX` fail too.
    /// `cast,no_check` and `cast,trunc` keep the bits unchecked. Returns the operand, evaluated.
    pub(crate) fn emit_cast_check(
        &mut self,
        f: &mut FnCtx,
        op: Operand,
        to: TypeId,
        span: Span,
        of_shift: bool,
    ) -> Result<Operand> {
        let op = match self.wide_cast_check(f, op, to, span)? {
            Ok(checked) => return Ok(checked),
            Err(op) => op,
        };

        if f.type_only || op.is_const() {
            return Ok(op);
        }

        let Some(check) = self.decide_cast_check((op.ty(), to), of_shift, span)? else {
            return Ok(op);
        };
        let (ty, x) = self.rvalue(f, op, span)?;

        check.emit(&mut f.b, x);

        Ok(Operand::Value {
            ty,
            val: x,
        })
    }

    /// The range check a runtime cast of an integer of type `from` to `to` needs, if any.
    fn decide_cast_check(
        &mut self,
        (from, to): (TypeId, TypeId),
        of_shift: bool,
        span: Span,
    ) -> Result<Option<CastCheck>> {
        let mode = self.options.cast_bounds_check();
        let plain_int = |s: &Self, t: TypeId| {
            !matches!(s.ty.types.kind(t), TypeKind::Enum(_))
                && !matches!(s.ty.types.kind(s.ty.types.repr(t)), TypeKind::Enum(_))
        };
        let (Some((sbits, ssigned)), Some((tbits, tsigned))) =
            (self.ty.types.int_info(from), self.ty.types.int_info(to))
        else {
            return Ok(None);
        };

        if mode == 0 || !plain_int(self, from) || !plain_int(self, to) || sbits > 64 || tbits > 64 {
            return Ok(None);
        }

        let range = |bits: u8, signed: bool| -> (i128, i128) {
            if signed {
                (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
            } else {
                (0, (1i128 << bits) - 1)
            }
        };
        let (smin, smax) = range(sbits, ssigned);
        let (tmin, tmax) = range(tbits, tsigned);

        if tmin <= smin && smax <= tmax {
            return Ok(None);
        }

        let Some(t) = self.ir_ty(from) else {
            return Ok(None);
        };
        // Constants are the bits of the source type.
        let bits = |v: i128| (v as u64) & (u64::MAX >> (64 - u32::from(sbits)));
        let code = ir::cast_check_code(u64::from(tbits / 8), tsigned, ssigned)
            | if of_shift {
                ir::CAST_OF_SHIFT
            } else {
                0
            };

        self.note_check_handler(span)?;

        Ok(Some(CastCheck {
            t,
            // Only a signed value can be below the target's minimum.
            low: (tmin > smin).then(|| bits(tmin)),
            high: (tmax < smax).then(|| bits(tmax)),
            signed: ssigned,
            code,
            fatal: mode == 2,
        }))
    }

    /// `cast(T) k` of an integer constant `k` checks the range at compile time, as a runtime
    /// cast would at run time: `cast(u8) -1` is an error, `cast(s8) 0xff` is `-1`.
    pub(crate) fn check_constant_cast(
        &self,
        op: &Operand,
        to: TypeId,
        (span, cast): (Span, Span),
    ) -> Result<()> {
        let Operand::Const {
            value: Value::Int(v),
            ..
        } = op
        else {
            return Ok(());
        };

        if matches!(self.ty.types.kind(to), TypeKind::Enum(_))
            || matches!(
                self.ty.types.kind(self.ty.types.repr(to)),
                TypeKind::Enum(_)
            )
        {
            return Ok(());
        }

        let Some((bits, signed)) = self.ty.types.int_info(to) else {
            return Ok(());
        };
        let bit_pattern = op.cast_bit_pattern();

        if int_constant_fits(*v, bits, signed, bit_pattern)
            || op.is_complement() && complement_in(*v, bits, signed).is_some()
        {
            return Ok(());
        }

        // A complement is a 64-bit pattern whose high bits repeat its sign: an explicit cast
        // keeps the low bits when they hold the same value (`xx ~4` is `-5` in an `s32`).
        let wrapped = *v - (1i128 << 64);

        if bit_pattern
            && (1i128 << 63..1i128 << 64).contains(v)
            && int_constant_fits(wrapped, bits, signed, false)
        {
            return Ok(());
        }

        let name = self.ty.types.name(to);
        let mut d = Diagnostic::new(
            Code::ConstantOutOfRange,
            span,
            format!(
                "constant {v} is out of range for {name}; write `cast,trunc({name})` to keep the low bits"
            ),
        );

        if let Some(suggestion) = self.cast_flag_suggestion(
            cast,
            ",trunc",
            format!("to keep the low bits, write `cast,trunc({name})`"),
        ) {
            d = d.with_suggestion(suggestion);
        }

        Err(Box::new(d))
    }

    /// A suggestion that adds `flag` (`,trunc`, `,force`) to the `cast(T)` written at `cast`.
    /// `None` for any other spelling of a cast (`xx x`).
    fn cast_flag_suggestion(&self, cast: Span, flag: &str, title: String) -> Option<Suggestion> {
        if !self.src.sources.snippet(cast).starts_with("cast(") {
            return None;
        }

        let at = Span {
            start: cast.start + 4,
            end: cast.start + 4,
            ..cast
        };

        Some(
            Suggestion::replace(title, at, flag, Applicability::MaybeIncorrect)
                .with_action(format!("Write `cast{flag}`")),
        )
    }

    /// Advice for a cast between types that have no conversion.
    fn cannot_cast_help(&self, from: TypeId, to: TypeId) -> Option<String> {
        let types = &self.ty.types;
        let (from_name, to_name) = (types.name(from), types.name(to));
        let single = |t| {
            matches!(
                types.kind(types.repr(t)),
                TypeKind::Bool
                    | TypeKind::Int { .. }
                    | TypeKind::Float { .. }
                    | TypeKind::Enum(_)
                    | TypeKind::Pointer(_)
            )
        };
        let aggregate = |t| {
            matches!(
                types.kind(types.repr(t)),
                TypeKind::Struct(_) | TypeKind::Array { .. } | TypeKind::String
            )
        };

        if aggregate(from) && single(to) {
            return Some(format!(
                "{from_name} holds several values: cast one of its members to {to_name} instead"
            ));
        }

        if single(from) && matches!(types.kind(types.repr(to)), TypeKind::Struct(_)) {
            return Some(format!(
                "build a {to_name} from its members with a struct literal instead: `{to_name}.{{...}}`"
            ));
        }

        if single(from) && to == TypeId::STRING {
            return Some(
                "to turn a number into text, format it: `tprint(\"%\", value)` (from Basic)".into(),
            );
        }

        None
    }

    /// `cast(T) x` / `xx x`.
    pub fn explicit_cast(
        &mut self,
        f: &mut FnCtx,
        op: Operand,
        to: TypeId,
        flags: ast::CastFlags,
        span: Span,
    ) -> Result<Operand> {
        // A procedure name casts like the procedure value it denotes.
        let op = match op {
            Operand::Procs(_) => {
                let (ty, val) = self.rvalue(f, op, span)?;

                Operand::Value {
                    ty,
                    val,
                }
            }
            op => op,
        };
        let from = op.ty();

        if from == to
            && !matches!(
                op,
                Operand::Const {
                    untyped: true,
                    ..
                }
            )
        {
            return Ok(op);
        }

        self.note_conversion(from, to, span.file);

        if flags.force
            && let Some(converted) = self.wide_reinterpret(f, op.clone(), to, span)?
        {
            return Ok(converted);
        }

        if let Some(converted) = self.wide_cast(f, op.clone(), to, span)? {
            return Ok(converted);
        }

        // `cast(u8, "\u001F")`: a one-character string is its byte, as it is implicitly.
        if let Operand::Const {
            value: Value::String(s),
            ..
        } = &op
            && s.len() == 1
            && self.ty.types.is_integer(self.ty.types.repr(to))
        {
            return self.explicit_cast(f, Operand::untyped_int(s[0] as i128), to, flags, span);
        }

        // Constant folding of numeric casts.
        let op = self.ty.seen_by(op, to);

        if let Operand::Const {
            value,
            untyped,
            ..
        } = &op
        {
            let folded = self.fold_cast(value, op.ty(), to, flags, *untyped);

            if let Some(value) = folded {
                return Ok(Operand::Const {
                    ty: to,
                    value,
                    untyped: false,
                    origin: Origin::Computed,
                });
            }
        }

        if matches!(
            op,
            Operand::Const {
                value: Value::String(_),
                ..
            }
        ) && self.ty.types.pointee(to) == Some(TypeId::U8)
        {
            return self.convert(f, op, to, Site::opaque(span));
        }

        if let Operand::Type(t) = op {
            if to == TypeId::TYPE {
                return Ok(Operand::Type(t));
            }

            // cast(*Type_Info) T: the descriptor address.
            let v = self.materialize(f, &Value::Type(t), TypeId::TYPE, span)?;

            return Ok(Operand::Value {
                ty: to,
                val: v,
            });
        }

        let untyped = matches!(
            op,
            Operand::Const {
                untyped: true,
                ..
            }
        );

        // A float literal tests for non-zero like any float; converted to an integer first it would
        // lose its fraction.
        if let Operand::Const {
            value: value @ Value::Float(..),
            ..
        } = &op
            && self.ty.types.repr(to) == TypeId::BOOL
        {
            return Ok(Operand::Const {
                ty: to,
                value: Value::Bool(value.truth() == Some(true)),
                untyped: false,
                origin: Origin::Computed,
            });
        }

        // A number, enum or pointer cast to `bool` tests for non-zero; keeping its low byte
        // would make `cast(bool) 2` a bool that `!` does not negate.
        if self.ty.types.repr(to) == TypeId::BOOL
            && self.ty.types.repr(from) != TypeId::BOOL
            && self.ir_ty(self.ty.types.repr(from)).is_some()
            && !untyped
        {
            let (ty, v) = self.rvalue(f, op, span)?;
            let val = self.truthy(f, ty, v, span)?;

            return Ok(Operand::Value {
                ty: to,
                val,
            });
        }

        if self.implicit_cost(from, untyped, to).is_some()
            && !self.ty.types.is_integer(to)
            && !self.ty.types.is_float(to)
        {
            return self.convert(f, op, to, Site::opaque(span));
        }

        self.cast_between_representations(f, op, to, flags, untyped, span)
    }

    /// The value of the constant `value` (of type `from`) cast to `to`, when the cast can be
    /// done at compile time.
    fn fold_cast(
        &self,
        value: &Value,
        from: TypeId,
        to: TypeId,
        flags: ast::CastFlags,
        untyped: bool,
    ) -> Option<Value> {
        let tr = self.ty.types.repr(to);
        let fr = self.ty.types.repr(from);
        // `cast,force` reinterprets bits between an integer and a float of one size, and converts
        // the value otherwise. An untyped literal has no size of its own, so it is always bits.
        let reinterprets = |int: TypeId, float: TypeId| {
            let width = if float == TypeId::F32 {
                32
            } else {
                64
            };

            untyped
                || self
                    .ty
                    .types
                    .int_info(int)
                    .is_some_and(|(bits, _)| u32::from(bits) == width)
        };

        match value {
            Value::Int(i)
                if self.ty.types.is_pointer(tr)
                    && (self.ty.types.is_integer(fr) || self.ty.types.is_pointer(fr)) =>
            {
                // A raw address is a scalar bit pattern, not a request to capture
                // pointed-to memory. Use the target width, never the host's usize.
                let bits = self.options.layout().ptr_bits() as u8;
                let address = crate::int_arith::wrap(*i, bits, false);

                Some(if address == 0 {
                    Value::Null
                } else {
                    Value::Int(address)
                })
            }
            // `cast,force` between same-size ints and floats reinterprets the bits.
            Value::Int(i) if flags.force && self.ty.types.is_float(tr) && reinterprets(fr, tr) => {
                Some(Value::float(if tr == TypeId::F32 {
                    f32::from_bits(*i as u32) as f64
                } else {
                    f64::from_bits(*i as u64)
                }))
            }
            Value::Float(x)
                if flags.force && self.ty.types.is_integer(tr) && reinterprets(tr, fr) =>
            {
                let bits = if fr == TypeId::F32 {
                    (x.value() as f32).to_bits() as i128
                } else {
                    x.value().to_bits() as i128
                };
                let (width, signed) = self.ty.types.int_info(tr).unwrap();

                Some(Value::Int(crate::int_arith::wrap(bits, width, signed)))
            }
            Value::Int(i) if self.ty.types.is_integer(tr) => {
                let (bits, signed) = self.ty.types.int_info(tr).unwrap();
                Some(Value::Int(crate::int_arith::wrap(*i, bits, signed)))
            }
            Value::Int(i) if self.ty.types.is_float(tr) => {
                Some(Value::float(int_to_float(high_bit::read_as(from, *i), tr)))
            }
            Value::Float(x) if self.ty.types.is_float(tr) => {
                Some(Value::float(if tr == TypeId::F32 {
                    x.value() as f32 as f64
                } else {
                    x.value()
                }))
            }
            Value::Float(x) if self.ty.types.is_integer(tr) => {
                let (bits, signed) = self.ty.types.int_info(tr).unwrap();

                Some(Value::Int(crate::int_arith::float_to_int(
                    x.value(),
                    bits,
                    signed,
                )))
            }
            Value::Bool(b) if self.ty.types.is_integer(tr) => Some(Value::Int(*b as i128)),
            Value::Int(i) if tr == TypeId::BOOL => Some(Value::Bool(*i != 0)),
            Value::Null if self.ir_ty(tr) == Some(Ty::Ptr) => Some(Value::Null),
            _ => None,
        }
    }

    /// The casts left once constants, procedures, types and `bool` are dealt with: reinterpreting
    /// bits, strings and arrays, and aggregates of the same size.
    fn cast_between_representations(
        &mut self,
        f: &mut FnCtx,
        op: Operand,
        to: TypeId,
        flags: ast::CastFlags,
        untyped: bool,
        span: Span,
    ) -> Result<Operand> {
        let from = op.ty();
        // Same-representation reinterpretations (distinct/enum/struct-of-same-size are not allowed except via pointer).
        let fr = self.ty.types.repr(from);
        let tr = self.ty.types.repr(to);

        if flags.force
            && let (Some(fi), Some(ti)) = (self.ir_ty(fr), self.ir_ty(tr))
            && fi.is_float() != ti.is_float()
            && self.size_of(fr, span)? == self.size_of(tr, span)?
        {
            let (_, v) = self.rvalue(f, op, span)?;
            let val = f.b.conv(ConvOp::Bitcast, fi, ti, v);

            return Ok(Operand::Value {
                ty: to,
                val,
            });
        }

        // A string constant cast to a fixed byte array of matching length.
        if let Operand::Const {
            value: Value::String(bytes),
            ..
        } = &op
            && let TypeKind::Array {
                elem,
                kind: ArrayKind::Fixed(n),
            } = self.ty.types.kind(tr).clone()
            && (elem == TypeId::U8 || elem == TypeId::S8)
            && n as usize == bytes.len()
        {
            return Ok(Operand::Const {
                ty: to,
                value: Value::Bytes(std::sync::Arc::new(crate::sema::value::Aggregate {
                    bytes: bytes.to_vec(),
                    relocs: Vec::new(),
                })),
                untyped: false,
                origin: Origin::Computed,
            });
        }

        // Strings and arrays cast to `bool` as "is non-empty".
        if tr == TypeId::BOOL && self.ir_ty(fr).is_none() && fr != TypeId::ANY {
            let (ty, v) = self.rvalue(f, op, span)?;
            let val = self.truthy(f, ty, v, span)?;

            return Ok(Operand::Value {
                ty: to,
                val,
            });
        }

        if self.ir_ty(fr).is_some() && self.ir_ty(tr).is_some() {
            let op = self.settle_untyped(op, Some(to));
            return self.scalar_convert(f, op, to, span);
        }

        if fr == tr {
            let (_, v) = self.rvalue(f, op, span)?;

            return Ok(Operand::Value {
                ty: to,
                val: v,
            });
        }

        // Array conversions. A view and a resizable array begin with a view's header, so theirs
        // is read in place. A fixed array has none: one is made, for elements that are the same
        // underneath.
        if let (
            TypeKind::Array {
                elem,
                kind,
            },
            TypeKind::Array {
                elem: to_elem,
                kind: ArrayKind::View,
            },
        ) = (
            self.ty.types.kind(fr).clone(),
            self.ty.types.kind(tr).clone(),
        ) && (!matches!(kind, ArrayKind::Fixed(_))
            || self.ty.types.repr(elem) == self.ty.types.repr(to_elem))
        {
            let op = if matches!(kind, ArrayKind::Fixed(_)) {
                let view = self.ty.types.array(elem, ArrayKind::View);

                self.convert(f, op, view, Site::opaque(span))?
            } else {
                op
            };
            let (_, addr) = self.address_of(f, op, span)?;

            f.lifetime_view(addr, addr, from, to, span);

            return Ok(Operand::Value {
                ty: to,
                val: addr,
            });
        }

        if self.implicit_cost(from, untyped, to).is_some() {
            return self.convert(f, op, to, Site::opaque(span));
        }

        // `string` and `[] u8` share the same layout (count, data).
        let is_bytes_view = |s: &Self, t: TypeId| {
            matches!(
                s.ty.types.kind(t),
                TypeKind::Array {
                    elem,
                    kind: ArrayKind::View,
                } if *elem == TypeId::U8
            )
        };

        if (from == TypeId::STRING && is_bytes_view(self, to))
            || (to == TypeId::STRING && is_bytes_view(self, from))
        {
            let (_, addr) = self.address_of(f, op, span)?;

            f.lifetime_view(addr, addr, from, to, span);

            return Ok(Operand::Place {
                ty: to,
                addr,
            });
        }

        // `xx bytes` where `bytes: [N] u8` / `[..] u8`: view the array, then as a string.
        if to == TypeId::STRING
            && let TypeKind::Array {
                elem: TypeId::U8, ..
            } = self.ty.types.kind(fr)
        {
            let view = self.ty.types.array(TypeId::U8, ArrayKind::View);
            let op = self.explicit_cast(f, op, view, flags, span)?;

            return self.explicit_cast(f, op, to, flags, span);
        }

        // `cast,force` reinterprets an aggregate as another of the same size.
        if flags.force
            && self.ir_ty(fr).is_none()
            && self.ir_ty(tr).is_none()
            && self.size_of(from, span)? == self.size_of(to, span)?
        {
            let (_, addr) = self.address_of(f, op, span)?;

            return Ok(Operand::Place {
                ty: to,
                addr,
            });
        }

        // A pointer to a value cast to a fixed array of the same size reads that value as the array.
        if let Some(pointee) = self.ty.types.pointee(fr)
            && pointee != TypeId::VOID
            && matches!(
                self.ty.types.kind(tr),
                TypeKind::Array {
                    kind: ArrayKind::Fixed(_),
                    ..
                }
            )
            && self.size_of(pointee, span)? == self.size_of(to, span)?
        {
            let (_, addr) = self.rvalue(f, op, span)?;

            return Ok(Operand::Place {
                ty: to,
                addr,
            });
        }

        let mut d = Diagnostic::new(
            Code::ConvertCannotCast,
            span,
            format!(
                "cannot cast {} to {}",
                self.ty.types.name(from),
                self.ty.types.name(to)
            ),
        );

        d = self.with_declaration_notes(d, (from, "source"), (to, "target"));
        // Aggregates of one size can be reinterpreted when the author asks for it.
        let same_size = self.ir_ty(fr).is_none()
            && self.ir_ty(tr).is_none()
            && matches!(
                (self.size_of(from, span), self.size_of(to, span)),
                (Ok(a), Ok(b)) if a == b
            );

        if let Some(suggestion) = self.as_member_suggestion(from, Wanted::Type(to)) {
            d = d.with_suggestion(suggestion);
        } else if same_size
            && let Some(suggestion) = self.cast_flag_suggestion(
                span,
                ",force",
                "both have the same size: `cast,force` reinterprets the bytes".into(),
            )
        {
            d = d.with_suggestion(suggestion);
        } else if let Some(help) = self.cannot_cast_help(from, to) {
            d = d.with_help(help);
        }

        Err(Box::new(d))
    }
}
