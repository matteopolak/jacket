//! The scalars kept in memory: `s128`, `u128`, `float128`, `float16`, and C's x87 `long double`
//! (`#jaic_type long_double`).
//!
//! Such a value is a memory-class type like a small struct: operands are addresses of values
//! (16 bytes, 2 for `float16`), and every operation is one `ir::Intrinsic::Wide` (floats) or
//! `ir::Intrinsic::WideInt` (integers). The LLVM backend lowers them to native
//! `half`/`fp128`/`x86_fp80`/`i128` arithmetic and the interpreter runs them in software
//! (`crate::wide_float`, `crate::int128`). Where the target's toolchain has no routines for an
//! operation (`float128` everywhere but Linux; `float16` on x86-64 outside Linux and on wasm;
//! 128-bit division, shifts and float conversions on Windows and wasm), the operation is a call
//! into `Runtime_Support`'s own instead (`stdlib/internal/soft-numbers`). Constants are encoded
//! at compile time into `Value::Bytes`.
use super::lower::{FnCtx, Operand, Origin};
use super::value::Aggregate;
use super::{Arc, Compiler, Result, Span, TypeId, Value, err};
use crate::ast::BinOp;
use crate::diagnostics::Code;
use crate::int128;
use crate::ir::{
    self, CmpOp, ConvOp, Intrinsic, Ty, Val, WideArith, WideFloat, WideIntArith, WideIntOp, WideOp,
};
use crate::lexer::FloatLiteralPrecision;
use crate::sema::TypeState;
use crate::target::{TargetCpu, TargetOs};
use crate::types::TypeKind;
use crate::wide_float;

mod casts;

/// Which scalar kept in memory a type is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Wide {
    Float(WideFloat),
    /// `s128` (`true`) or `u128`.
    Int(bool),
}

/// Whether the target's toolchain lacks the binary128 routines (compiler-rt's or libgcc's
/// `__addtf3` family) that native `fp128` code calls: only Linux on x86-64 and arm64 links them.
pub(crate) fn float128_needs_runtime(os: TargetOs, cpu: TargetCpu) -> bool {
    !(os == TargetOs::Linux && matches!(cpu, TargetCpu::X64 | TargetCpu::Arm64))
}

/// Whether the target lacks native `half` conversions: arm64 has the instructions and Linux on
/// x86-64 links libgcc's `__extendhfsf2` family; elsewhere `float16` runs in `Runtime_Support`.
pub(crate) fn float16_needs_runtime(os: TargetOs, cpu: TargetCpu) -> bool {
    !(cpu == TargetCpu::Arm64 || (os == TargetOs::Linux && cpu == TargetCpu::X64))
}

/// Whether the target's toolchain lacks the 128-bit integer routines (`__divti3`, `__ashlti3`,
/// `__floattidf`...) that native `i128` code calls: Linux, macOS and iOS on x86-64 and arm64 link them.
pub(crate) fn int128_needs_runtime(os: TargetOs, cpu: TargetCpu) -> bool {
    !(matches!(os, TargetOs::Linux | TargetOs::MacOS | TargetOs::IOS)
        && matches!(cpu, TargetCpu::X64 | TargetCpu::Arm64))
}

fn bytes_value(bytes: &[u8]) -> Value {
    Value::Bytes(Arc::new(Aggregate {
        bytes: bytes.to_vec(),
        relocs: Vec::new(),
    }))
}

/// `bytes`, a float of format `fmt` in `wide_float`'s little-endian order, as a big-endian
/// machine stores it, or back: the value's bytes reversed.
fn swap_float_bytes(fmt: WideFloat, bytes: &mut wide_float::Bytes) {
    bytes[..fmt.size()].reverse();
}

/// A wide constant's bytes, zero-filled to 16.
fn const_bytes(value: &Value) -> Option<[u8; 16]> {
    let Value::Bytes(agg) = value else {
        return None;
    };
    let mut out = [0u8; 16];

    out.get_mut(..agg.bytes.len())?.copy_from_slice(&agg.bytes);
    Some(out)
}

impl TypeState {
    /// Which scalar kept in memory `ty` is, through enums and distinct wrappers.
    pub(super) fn wide(&self, ty: TypeId) -> Option<Wide> {
        match self.types.kind(self.types.repr(ty)) {
            TypeKind::WideFloat(fmt) => Some(Wide::Float(fmt.format())),
            TypeKind::WideInt {
                signed,
            } => Some(Wide::Int(*signed)),
            _ => None,
        }
    }
}

/// The type, format and bits of the `0h` literal `text` when it has 4 hex digits (`float16`) or
/// 32 (`float128`).
pub(super) fn hex_wide_float(text: &str) -> Option<(TypeId, WideFloat, u128)> {
    let digits = text.trim_start_matches('-');
    let digits = digits
        .strip_prefix("0h")
        .or_else(|| digits.strip_prefix("0H"))?;
    let digits: String = digits.chars().filter(|&c| c != '_').collect();
    let (ty, fmt) = match digits.len() {
        4 => (TypeId::F16, WideFloat::Binary16),
        32 => (TypeId::F128, WideFloat::Binary128),
        _ => return None,
    };

    Some((ty, fmt, u128::from_str_radix(&digits, 16).ok()?))
}

/// The number `value` as text when `float16` turns it into infinity or zero.
pub(super) fn out_of_float16(value: &Value) -> Option<String> {
    let (number, bytes, written) = match value {
        Value::Int(i) => (
            *i as f64,
            wide_float::from_i128(WideFloat::Binary16, *i),
            i.to_string(),
        ),
        Value::Float(x, _) => (
            *x,
            wide_float::from_f64(WideFloat::Binary16, *x),
            format!("{x:e}"),
        ),
        _ => return None,
    };
    let rounded = wide_float::to_f64(WideFloat::Binary16, &bytes);

    (number.is_finite() && number != 0.0 && (rounded.is_infinite() || rounded == 0.0))
        .then_some(written)
}

impl Compiler {
    pub(super) fn big_endian(&self) -> bool {
        self.options.layout().endian == crate::layout::Endian::Big
    }

    /// A float constant of format `fmt` from its bytes in `wide_float`'s order: the bytes it
    /// takes in the target's memory.
    pub(super) fn float_value(&self, fmt: WideFloat, mut bytes: wide_float::Bytes) -> Value {
        if self.big_endian() {
            swap_float_bytes(fmt, &mut bytes);
        }

        bytes_value(&bytes[..fmt.size()])
    }

    /// The bytes of float constant `value` of format `fmt` in `wide_float`'s order.
    pub(super) fn float_bytes(&self, fmt: WideFloat, value: &Value) -> Option<wide_float::Bytes> {
        let mut bytes = const_bytes(value)?;

        if self.big_endian() {
            swap_float_bytes(fmt, &mut bytes);
        }

        Some(bytes)
    }

    /// An integer or float constant as a wide float constant, when it is one.
    pub(super) fn wide_const(&self, fmt: WideFloat, value: &Value) -> Option<Value> {
        let bytes = match value {
            Value::Int(i) => wide_float::from_i128(fmt, *i),
            Value::Float(x, _) => wide_float::from_f64(fmt, *x),
            _ => return None,
        };

        Some(self.float_value(fmt, bytes))
    }

    /// Refuses the untyped constant `value` where it becomes a `float16` that cannot stand for it.
    /// As with `float32`, a number that would turn into infinity or zero, and the bits of a wider
    /// type, need an explicit cast. `float16` has too few digits to refuse one that is rounded.
    pub(super) fn check_float16_constant(value: &Value, origin: Origin, span: Span) -> Result<()> {
        let bits_of = match (value, origin) {
            (Value::Float(_, FloatLiteralPrecision::Float32), _) => Some("float32"),
            (
                Value::Float(_, FloatLiteralPrecision::Float64),
                Origin::Literal(crate::ast::Spelling::Radix),
            ) => Some("float64"),
            _ => None,
        };

        if let Some(from) = bits_of {
            return err(
                Code::BinaryFloatingLiteral,
                span,
                format!("this bit pattern is a {from} (convert with `cast(float16)` to round it)"),
            );
        }

        if let Some(written) = out_of_float16(value) {
            return err(
                Code::ConstantOutOfRange,
                span,
                format!(
                    "constant {written} does not fit in float16 (convert with `cast(float16)` to round it)"
                ),
            );
        }

        Ok(())
    }

    /// The bits of a 128-bit integer constant: its 16 bytes, or an integer constant's value.
    pub(super) fn wide_int_bits(&self, value: &Value) -> Option<u128> {
        match value {
            Value::Int(i) => Some(*i as u128),
            Value::Bytes(_) => Some(int128::from_bytes(const_bytes(value)?, self.big_endian())),
            _ => None,
        }
    }

    /// The constant holding the 128-bit integer `bits`.
    pub(super) fn wide_int_value(&self, bits: u128) -> Value {
        bytes_value(&int128::to_bytes(bits, self.big_endian()))
    }

    /// An integer constant as an `s128` or `u128` constant; `None` when it does not fit.
    pub(super) fn wide_int_const(&self, signed: bool, value: &Value) -> Option<Value> {
        match value {
            Value::Int(i) if signed || *i >= 0 => Some(self.wide_int_value(*i as u128)),
            Value::Bytes(_) => const_bytes(value).map(|b| bytes_value(&b)),
            _ => None,
        }
    }

    /// A fresh 16-byte slot for a 128-bit integer result.
    fn wide_slot(f: &mut FnCtx) -> Val {
        f.b.alloca(16, 16)
    }

    /// A fresh slot for a float result of format `fmt`.
    fn float_slot(f: &mut FnCtx, fmt: WideFloat) -> Val {
        let size = fmt.size() as u64;

        f.b.alloca(size, size)
    }

    /// The runtime procedure that does `name`'s work on targets without the toolchain routine,
    /// when `Runtime_Support` is loaded.
    fn wide_runtime(&mut self, f: &FnCtx, name: &str, span: Span) -> Result<Option<ir::FuncId>> {
        if f.type_only {
            return Ok(None);
        }

        let Some(proc) = self.private_runtime_procedure(name, span)? else {
            return Ok(None);
        };

        match self.proc_func(proc, span)? {
            crate::sema::procs::ProcTarget::Func(func) => Ok(Some(func)),
            crate::sema::procs::ProcTarget::Foreign(_) => err(
                Code::InternalError,
                span,
                format!(
                    "internal compiler error: private runtime extension `{name}` must be defined in Jai"
                ),
            ),
        }
    }

    /// The soft-numbers procedures that the operations in the program which `caps` lack would
    /// call, instantiated now that the backend is known and recorded in
    /// `Program::soft_float_routines` for `ir::legalize_func`. Without `Runtime_Support` there
    /// are none, and the operation stays a gap the backend names.
    pub(super) fn instantiate_soft_routines(&mut self, caps: ir::Capabilities) -> Result<()> {
        loop {
            let program = &self.out.program;
            let mut wanted: Vec<String> = program
                .funcs
                .iter()
                .flatten()
                .flat_map(|func| ir::soft_routines_wanted(func, caps))
                .filter(|name| !program.soft_float_routines.contains_key(name))
                .collect();

            wanted.sort();
            wanted.dedup();

            let mut added = false;

            for name in wanted {
                let Some(proc) = self.private_runtime_procedure(&name, Span::NONE)? else {
                    continue;
                };
                let crate::sema::procs::ProcTarget::Func(func) =
                    self.proc_func(proc, Span::NONE)?
                else {
                    return err(
                        Code::InternalError,
                        Span::NONE,
                        format!(
                            "internal compiler error: private runtime extension `{name}` must be defined in Jai"
                        ),
                    );
                };

                self.out.program.soft_float_routines.insert(name, func);
                added = true;
            }

            if !added {
                return Ok(());
            }

            self.drain_bodies()?;
        }
    }

    /// Whether float operation `op` on format `fmt` is a call into `Runtime_Support`: every
    /// one where the target's toolchain lacks the format's routines, and those whose native
    /// lowering would need a routine few toolchains have (`__floatdihf`, `__trunctfhf2`).
    fn float_op_needs_runtime(&self, op: WideOp, fmt: WideFloat) -> bool {
        let (os, cpu) = (self.options.os(), self.options.cpu());

        match fmt {
            WideFloat::Binary128 | WideFloat::LongBinary128 => {
                float128_needs_runtime(os, cpu) || op == WideOp::ToF16
            }
            WideFloat::Binary16 => {
                float16_needs_runtime(os, cpu)
                    || matches!(
                        op,
                        WideOp::FromS64 | WideOp::FromU64 | WideOp::FromS128 | WideOp::FromU128
                    )
            }
            // The x87's routines are the toolchain's, but for `__truncxfhf2`.
            WideFloat::X87 => op == WideOp::ToF16,
        }
    }

    /// Emit float operation `op` on format `fmt`: the intrinsic, or where
    /// [`Self::float_op_needs_runtime`], the call into `Runtime_Support` that does it.
    pub(super) fn wide_float_op(
        &mut self,
        f: &mut FnCtx,
        (op, fmt): (WideOp, WideFloat),
        args: Vec<Val>,
        rets: &[Ty],
        span: Span,
    ) -> Result<Option<Val>> {
        if self.float_op_needs_runtime(op, fmt) {
            let name = ir::soft_routine(op, fmt);

            if let Some(func) = self.wide_runtime(f, &name, span)? {
                let WideOp::Cmp(cmp) = op else {
                    let r = f.b.call(ir::Callee::Func(func), args, rets);
                    return Ok((!rets.is_empty()).then(|| r.get(0)));
                };
                // -1, 0 or 1 for the order, 2 when either operand is NaN.
                let order = f.b.call(ir::Callee::Func(func), args, &[Ty::I32]).get(0);
                let is = |f: &mut FnCtx, v: i32| {
                    let k = f.b.iconst(Ty::I32, v as u32 as u64);
                    f.b.cmp(CmpOp::Eq, Ty::I32, order, k)
                };
                let either = |f: &mut FnCtx, a: i32, b: i32| {
                    let (x, y) = (is(f, a), is(f, b));
                    f.b.bin(ir::BinOp::Or, Ty::I8, x, y)
                };
                let yes = match cmp {
                    CmpOp::FEq => is(f, 0),
                    CmpOp::FNe => {
                        let equal = is(f, 0);
                        let one = f.b.iconst(Ty::I8, 1);

                        f.b.bin(ir::BinOp::Xor, Ty::I8, equal, one)
                    }
                    CmpOp::FLt => is(f, -1),
                    CmpOp::FLe => either(f, -1, 0),
                    CmpOp::FGt => is(f, 1),
                    _ => either(f, 1, 0),
                };

                return Ok(Some(yes));
            }
        }

        let r = f.b.intrinsic(Intrinsic::Wide(op, fmt), args, rets);
        Ok((!rets.is_empty()).then(|| r.get(0)))
    }

    /// Emit 128-bit integer operation `op`: the intrinsic, or on a target whose toolchain lacks
    /// the routine native code would call for it, the call into `Runtime_Support` that does it.
    fn wide_int_op(
        &mut self,
        f: &mut FnCtx,
        (op, signed): (WideIntOp, bool),
        args: Vec<Val>,
        rets: &[Ty],
        span: Span,
    ) -> Result<Option<Val>> {
        if int128_needs_runtime(self.options.os(), self.options.cpu()) {
            let name = match (op, signed) {
                (WideIntOp::Arith(WideIntArith::Mul), _) => Some("__jaic_int128_multiply"),
                (WideIntOp::Overflows(WideIntArith::Mul), true) => {
                    Some("__jaic_s128_multiply_overflows")
                }
                (WideIntOp::Overflows(WideIntArith::Mul), false) => {
                    Some("__jaic_u128_multiply_overflows")
                }
                (WideIntOp::Arith(WideIntArith::Div), true) => Some("__jaic_s128_divide"),
                (WideIntOp::Arith(WideIntArith::Div), false) => Some("__jaic_u128_divide"),
                (WideIntOp::Arith(WideIntArith::Rem), true) => Some("__jaic_s128_remainder"),
                (WideIntOp::Arith(WideIntArith::Rem), false) => Some("__jaic_u128_remainder"),
                (WideIntOp::Shl, _) => Some("__jaic_int128_shift_left"),
                (WideIntOp::Shr, true) => Some("__jaic_s128_shift_right"),
                (WideIntOp::Shr, false) => Some("__jaic_u128_shift_right"),
                (WideIntOp::FromF64 | WideIntOp::FromF32, true) => Some("__jaic_s128_from_float64"),
                (WideIntOp::FromF64 | WideIntOp::FromF32, false) => {
                    Some("__jaic_u128_from_float64")
                }
                (WideIntOp::ToF64, true) => Some("__jaic_s128_to_float64"),
                (WideIntOp::ToF64, false) => Some("__jaic_u128_to_float64"),
                (WideIntOp::ToF32, true) => Some("__jaic_s128_to_float32"),
                (WideIntOp::ToF32, false) => Some("__jaic_u128_to_float32"),
                _ => None,
            };

            if let Some(name) = name
                && let Some(func) = self.wide_runtime(f, name, span)?
            {
                let mut args = args;

                if op == WideIntOp::FromF32 {
                    // Widening a `float32` is exact, so one runtime routine serves both.
                    args[1] = f.b.conv(ConvOp::FExt, Ty::F32, Ty::F64, args[1]);
                }

                let r = f.b.call(ir::Callee::Func(func), args, rets);

                return Ok((!rets.is_empty()).then(|| r.get(0)));
            }
        }

        let r = f.b.intrinsic(Intrinsic::WideInt(op, signed), args, rets);
        Ok((!rets.is_empty()).then(|| r.get(0)))
    }

    /// The address of a 16-byte copy of constant `bits`, for an operand of a wide operation.
    fn wide_int_constant_slot(
        &mut self,
        f: &mut FnCtx,
        ty: TypeId,
        bits: u128,
        span: Span,
    ) -> Result<Val> {
        let value = self.wide_int_value(bits);
        self.materialize(f, &value, ty, span)
    }

    /// `a op b` on two wide operands (already converted to the wide type `ty`). `rhs` is the
    /// shift amount's own type for a shift.
    pub(super) fn wide_binary(
        &mut self,
        f: &mut FnCtx,
        (ty, rhs_ty): (TypeId, TypeId),
        op: BinOp,
        (x, y): (Val, Val),
        span: Span,
    ) -> Result<Operand> {
        match self.ty.wide(ty).expect("a wide type") {
            Wide::Float(fmt) => self.wide_float_binary(f, (ty, fmt), op, (x, y), span),
            Wide::Int(signed) => self.wide_int_binary(f, (ty, rhs_ty, signed), op, (x, y), span),
        }
    }

    fn operator_not_defined(&self, op: BinOp, ty: TypeId, span: Span) -> Result<Operand> {
        err(
            Code::BinaryOperatorNotDefined2,
            span,
            format!(
                "operator {} is not defined for {}",
                super::calls::binop_text(op),
                self.ty.types.name(ty)
            ),
        )
    }

    fn wide_float_binary(
        &mut self,
        f: &mut FnCtx,
        (ty, fmt): (TypeId, WideFloat),
        op: BinOp,
        (x, y): (Val, Val),
        span: Span,
    ) -> Result<Operand> {
        let cmp = match op {
            BinOp::Eq => Some(CmpOp::FEq),
            BinOp::Ne => Some(CmpOp::FNe),
            BinOp::Lt => Some(CmpOp::FLt),
            BinOp::Le => Some(CmpOp::FLe),
            BinOp::Gt => Some(CmpOp::FGt),
            BinOp::Ge => Some(CmpOp::FGe),
            _ => None,
        };

        if let Some(cmp) = cmp {
            let r = self
                .wide_float_op(f, (WideOp::Cmp(cmp), fmt), vec![x, y], &[Ty::I8], span)?
                .expect("a comparison result");

            return Ok(Operand::Value {
                ty: TypeId::BOOL,
                val: r,
            });
        }

        let kind = match op {
            BinOp::Add => WideArith::Add,
            BinOp::Sub => WideArith::Sub,
            BinOp::Mul => WideArith::Mul,
            BinOp::Div => WideArith::Div,
            _ => return self.operator_not_defined(op, ty, span),
        };
        let dst = Self::float_slot(f, fmt);

        self.wide_float_op(f, (WideOp::Arith(kind), fmt), vec![dst, x, y], &[], span)?;
        Ok(Operand::Value {
            ty,
            val: dst,
        })
    }

    fn wide_int_binary(
        &mut self,
        f: &mut FnCtx,
        (ty, rhs_ty, signed): (TypeId, TypeId, bool),
        op: BinOp,
        (x, y): (Val, Val),
        span: Span,
    ) -> Result<Operand> {
        let ordered = |s: CmpOp, u: CmpOp| {
            if signed {
                s
            } else {
                u
            }
        };
        let cmp = match op {
            BinOp::Eq => Some(CmpOp::Eq),
            BinOp::Ne => Some(CmpOp::Ne),
            BinOp::Lt => Some(ordered(CmpOp::SLt, CmpOp::ULt)),
            BinOp::Le => Some(ordered(CmpOp::SLe, CmpOp::ULe)),
            BinOp::Gt => Some(ordered(CmpOp::SGt, CmpOp::UGt)),
            BinOp::Ge => Some(ordered(CmpOp::SGe, CmpOp::UGe)),
            _ => None,
        };

        if let Some(cmp) = cmp {
            let r = self
                .wide_int_op(
                    f,
                    (WideIntOp::Cmp(cmp), signed),
                    vec![x, y],
                    &[Ty::I8],
                    span,
                )?
                .expect("a comparison result");

            return Ok(Operand::Value {
                ty: TypeId::BOOL,
                val: r,
            });
        }

        if matches!(op, BinOp::Shl | BinOp::Shr) {
            let amount = self.wide_shift_amount(f, rhs_ty, y, span)?;
            let shift = if op == BinOp::Shl {
                WideIntOp::Shl
            } else {
                WideIntOp::Shr
            };
            let dst = Self::wide_slot(f);

            self.wide_int_op(f, (shift, signed), vec![dst, x, amount], &[], span)?;

            return Ok(Operand::Value {
                ty,
                val: dst,
            });
        }

        let kind = match op {
            BinOp::Add => WideIntArith::Add,
            BinOp::Sub => WideIntArith::Sub,
            BinOp::Mul => WideIntArith::Mul,
            BinOp::Div => WideIntArith::Div,
            BinOp::Rem => WideIntArith::Rem,
            BinOp::BitAnd => WideIntArith::And,
            BinOp::BitOr => WideIntArith::Or,
            BinOp::BitXor => WideIntArith::Xor,
            _ => return self.operator_not_defined(op, ty, span),
        };

        if matches!(kind, WideIntArith::Div | WideIntArith::Rem) && !f.type_only {
            self.wide_divisor_check(f, ty, signed, y, span)?;
        }

        let dst = Self::wide_slot(f);

        self.wide_int_op(
            f,
            (WideIntOp::Arith(kind), signed),
            vec![dst, x, y],
            &[],
            span,
        )?;

        if self.options.arithmetic_overflow_check() != 0
            && self.ns.runtime_support.is_some()
            && !f.checks_off.no_aoc()
            && !f.type_only
            && matches!(
                kind,
                WideIntArith::Add | WideIntArith::Sub | WideIntArith::Mul
            )
            && !matches!(self.ty.types.kind(ty), TypeKind::Enum(_))
        {
            let overflowed = self
                .wide_int_op(
                    f,
                    (WideIntOp::Overflows(kind), signed),
                    vec![x, y],
                    &[Ty::I8],
                    span,
                )?
                .expect("an overflow flag");
            let low = |c: &mut Self, f: &mut FnCtx, v: Val| {
                c.wide_int_op(f, (WideIntOp::ToI64, signed), vec![v], &[Ty::I64], span)
                    .map(|r| r.expect("a conversion result"))
            };
            let operator = match kind {
                WideIntArith::Add => ir::BinOp::Add,
                WideIntArith::Sub => ir::BinOp::Sub,
                _ => ir::BinOp::Mul,
            };
            let fail = f.b.new_block();
            let cont = f.b.new_block();

            f.b.check_branch(overflowed, fail, cont, ir::CheckKind::Overflow);
            f.b.switch_to(fail);
            // The report shows the low 64 bits of each operand.
            let (left, right) = (low(self, f, x)?, low(self, f, y)?);

            self.report_overflow(f, (operator, signed, 16), (left, right), span)?;
            f.b.jump(cont);
            f.b.switch_to(cont);
        }

        Ok(Operand::Value {
            ty,
            val: dst,
        })
    }

    /// A shift amount of type `ty` as an `I64` register: a 128-bit amount past 64 bits is a
    /// huge shift, which leaves nothing.
    fn wide_shift_amount(&mut self, f: &mut FnCtx, ty: TypeId, y: Val, span: Span) -> Result<Val> {
        if let Some(Wide::Int(signed)) = self.ty.wide(ty) {
            let low = self
                .wide_int_op(f, (WideIntOp::ToI64, signed), vec![y], &[Ty::I64], span)?
                .expect("a conversion result");
            let shifted = Self::wide_slot(f);
            let sixty_four = f.b.iconst(Ty::I64, 64);

            self.wide_int_op(
                f,
                (WideIntOp::Shr, false),
                vec![shifted, y, sixty_four],
                &[],
                span,
            )?;
            let high = self
                .wide_int_op(
                    f,
                    (WideIntOp::ToI64, false),
                    vec![shifted],
                    &[Ty::I64],
                    span,
                )?
                .expect("a conversion result");
            let zero = f.b.iconst(Ty::I64, 0);
            let huge = f.b.cmp(CmpOp::Ne, Ty::I64, high, zero);
            // All ones when the high half is set, so the shift leaves nothing.
            let huge = f.b.conv(ConvOp::ZExt, Ty::I8, Ty::I64, huge);
            let mask = f.b.bin(ir::BinOp::Sub, Ty::I64, zero, huge);

            return Ok(f.b.bin(ir::BinOp::Or, Ty::I64, low, mask));
        }

        let Some(t) = self.ir_ty(ty) else {
            return err(
                Code::BinaryOperatorNotDefined2,
                span,
                format!(
                    "a shift amount must be an integer, not {}",
                    self.ty.types.name(ty)
                ),
            );
        };

        if t == Ty::I64 {
            return Ok(y);
        }

        // A shift amount is a count: a narrower one zero-extends.
        Ok(f.b.conv(ConvOp::ZExt, t, Ty::I64, y))
    }

    /// Stop at a zero divisor, as integer division does.
    fn wide_divisor_check(
        &mut self,
        f: &mut FnCtx,
        ty: TypeId,
        signed: bool,
        y: Val,
        span: Span,
    ) -> Result<()> {
        let zero = self.wide_int_constant_slot(f, ty, 0, span)?;
        let is_zero = self
            .wide_int_op(
                f,
                (WideIntOp::Cmp(CmpOp::Eq), signed),
                vec![y, zero],
                &[Ty::I8],
                span,
            )?
            .expect("a comparison result");
        let fail = f.b.new_block();
        let cont = f.b.new_block();

        f.b.branch(is_zero, fail, cont);
        f.b.switch_to(fail);
        self.emit_trap(f, ir::CheckReason::DivideByZero, span)?;
        f.b.switch_to(cont);
        Ok(())
    }

    /// `-x` or `~x` on a wide value of type `ty`.
    pub(super) fn wide_unary(
        &mut self,
        f: &mut FnCtx,
        wide: Wide,
        (ty, complement): (TypeId, bool),
        x: Val,
        span: Span,
    ) -> Result<Operand> {
        let dst = match wide {
            Wide::Float(fmt) => Self::float_slot(f, fmt),
            Wide::Int(_) => Self::wide_slot(f),
        };

        match wide {
            Wide::Float(_) if complement => {
                return err(
                    Code::UnsupportedOperation,
                    span,
                    format!("cannot bit-complement {}", self.ty.types.name(ty)),
                );
            }
            Wide::Float(fmt) => {
                self.wide_float_op(f, (WideOp::Neg, fmt), vec![dst, x], &[], span)?;
            }
            Wide::Int(signed) => {
                let op = if complement {
                    WideIntOp::Not
                } else {
                    WideIntOp::Neg
                };

                self.wide_int_op(f, (op, signed), vec![dst, x], &[], span)?;
            }
        }

        Ok(Operand::Value {
            ty,
            val: dst,
        })
    }

    /// Whether the wide value `x` is nonzero, as a 0/1 `I8` condition.
    pub(super) fn wide_truthy(
        &mut self,
        f: &mut FnCtx,
        ty: TypeId,
        x: Val,
        span: Span,
    ) -> Result<Option<Val>> {
        let Some(wide) = self.ty.wide(ty) else {
            return Ok(None);
        };
        let zero = match wide {
            Wide::Int(_) => self.wide_int_value(0),
            Wide::Float(fmt) => self.wide_const(fmt, &Value::Int(0)).expect("zero converts"),
        };
        let zero = self.materialize(f, &zero, ty, span)?;
        let ne = match wide {
            Wide::Int(signed) => self.wide_int_op(
                f,
                (WideIntOp::Cmp(CmpOp::Ne), signed),
                vec![x, zero],
                &[Ty::I8],
                span,
            )?,
            Wide::Float(fmt) => self.wide_float_op(
                f,
                (WideOp::Cmp(CmpOp::FNe), fmt),
                vec![x, zero],
                &[Ty::I8],
                span,
            )?,
        };

        Ok(ne)
    }
}

impl Compiler {
    /// Fold `a op b` when both are constants and one is wide: exactly, in the wide type.
    pub(super) fn wide_fold(
        &self,
        op: BinOp,
        (lt, lv): (TypeId, &Value),
        (rt, rv): (TypeId, &Value),
    ) -> Result<Option<Operand>> {
        let ty = if self.ty.wide(lt).is_some() {
            lt
        } else {
            rt
        };

        match self.ty.wide(ty) {
            Some(Wide::Float(fmt)) => Ok(self.wide_float_fold(fmt, ty, op, lv, rv)),
            Some(Wide::Int(signed)) => self.wide_int_fold((ty, signed), op, (rt, lv, rv)),
            None => Ok(None),
        }
    }

    fn wide_float_fold(
        &self,
        fmt: WideFloat,
        ty: TypeId,
        op: BinOp,
        lv: &Value,
        rv: &Value,
    ) -> Option<Operand> {
        let bytes = |v: &Value| -> Option<wide_float::Bytes> {
            match v {
                Value::Bytes(_) => self.float_bytes(fmt, v),
                other => self.float_bytes(fmt, &self.wide_const(fmt, other)?),
            }
        };
        let (a, b) = (bytes(lv)?, bytes(rv)?);
        let arith = |kind| wide_float::arith(fmt, kind, &a, &b);
        let result = match op {
            BinOp::Add => arith(WideArith::Add),
            BinOp::Sub => arith(WideArith::Sub),
            BinOp::Mul => arith(WideArith::Mul),
            BinOp::Div => arith(WideArith::Div),
            _ => {
                use std::cmp::Ordering::{Equal, Greater, Less};
                let order = wide_float::compare(fmt, &a, &b);
                let yes = match op {
                    BinOp::Eq => order == Some(Equal),
                    BinOp::Ne => order != Some(Equal),
                    BinOp::Lt => order == Some(Less),
                    BinOp::Le => matches!(order, Some(Less | Equal)),
                    BinOp::Gt => order == Some(Greater),
                    BinOp::Ge => matches!(order, Some(Greater | Equal)),
                    _ => return None,
                };

                return Some(Operand::bool(yes));
            }
        };

        Some(Operand::Const {
            ty,
            value: self.float_value(fmt, result),
            untyped: false,
            origin: Origin::Computed,
        })
    }

    fn wide_int_fold(
        &self,
        (ty, signed): (TypeId, bool),
        op: BinOp,
        (rt, lv, rv): (TypeId, &Value, &Value),
    ) -> Result<Option<Operand>> {
        let (Some(a), Some(b)) = (self.wide_int_bits(lv), self.wide_int_bits(rv)) else {
            return Ok(None);
        };
        let value = |bits: u128| Operand::Const {
            ty,
            value: self.wide_int_value(bits),
            untyped: false,
            origin: Origin::Computed,
        };
        // A 128-bit constant is held as bytes, so only a narrower one shows its sign here. It is
        // below every unsigned value.
        let negative = |v: &Value| !signed && matches!(v, Value::Int(i) if *i < 0);
        let order = match (negative(lv), negative(rv)) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => int128::compare(signed, a, b),
        };
        let kind = match op {
            BinOp::Eq => return Ok(Some(Operand::bool(order.is_eq()))),
            BinOp::Ne => return Ok(Some(Operand::bool(order.is_ne()))),
            BinOp::Lt => return Ok(Some(Operand::bool(order.is_lt()))),
            BinOp::Le => return Ok(Some(Operand::bool(order.is_le()))),
            BinOp::Gt => return Ok(Some(Operand::bool(order.is_gt()))),
            BinOp::Ge => return Ok(Some(Operand::bool(order.is_ge()))),
            BinOp::Shl | BinOp::Shr => {
                // The amount is a count in its own type: a negative one is a huge shift.
                let amount = match self.ty.wide(rt) {
                    Some(_) if b >> 64 != 0 => u64::MAX,
                    Some(_) => b as u64,
                    None if (b as i128) < 0 => u64::MAX,
                    None => u64::try_from(b).unwrap_or(u64::MAX),
                };

                return Ok(Some(value(if op == BinOp::Shl {
                    int128::shl(a, amount)
                } else {
                    int128::shr(signed, a, amount)
                })));
            }
            BinOp::Add => WideIntArith::Add,
            BinOp::Sub => WideIntArith::Sub,
            BinOp::Mul => WideIntArith::Mul,
            BinOp::Div => WideIntArith::Div,
            BinOp::Rem => WideIntArith::Rem,
            BinOp::BitAnd => WideIntArith::And,
            BinOp::BitOr => WideIntArith::Or,
            BinOp::BitXor => WideIntArith::Xor,
            _ => return Ok(None),
        };

        match int128::arith(kind, signed, a, b) {
            Some(bits) => Ok(Some(value(bits))),
            None => err(
                Code::ConstantOutOfRange,
                Span::NONE,
                "division by zero in a constant expression",
            ),
        }
    }
}

impl TypeState {
    /// The memory-only ABI class of a wide float, for `AggLayout`s.
    pub(super) fn wide_abi_class(&self, ty: TypeId) -> Option<Ty> {
        match self.types.kind(self.types.repr(ty)) {
            TypeKind::WideFloat(fmt) => Ty::wide(fmt.format()),
            _ => None,
        }
    }
}
