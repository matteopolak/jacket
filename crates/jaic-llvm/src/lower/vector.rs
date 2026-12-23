//! `Inst::Vector`: an element-wise operation on vectors in memory, as `<N x T>` instructions.
//!
//! The IR's rules are the lane loop's: integers wrap, floats are IEEE with no fast-math flags,
//! `min` is `a < b ? a : b` (so a NaN or two zeros give `b`), and a comparison gives lanes of all
//! ones or zeros, where only `!=` holds for a NaN. Nothing here makes undef or poison.
use inkwell::types::{BasicTypeEnum, VectorType};
use inkwell::values::{BasicValue, BasicValueEnum, VectorValue};
use inkwell::{FloatPredicate, IntPredicate};
use jaic::ir::{LaneKind, LaneOp, LaneSpec, Ty, Val};

use super::error::Error;
use super::state::FnState;
use super::{Backend, R};

impl<'ctx> Backend<'ctx, '_> {
    pub(super) fn vector(
        &self,
        st: &mut FnState<'ctx>,
        spec: LaneSpec,
        dst: Val,
        a: Val,
        b: Val,
    ) -> R<()> {
        let lane = self.ll(match (spec.kind, spec.size) {
            (LaneKind::Float, 4) => Ty::F32,
            (LaneKind::Float, _) => Ty::F64,
            (_, 1) => Ty::I8,
            (_, 2) => Ty::I16,
            (_, 4) => Ty::I32,
            _ => Ty::I64,
        });
        let count = u32::from(spec.count);
        let ty = match lane {
            BasicTypeEnum::FloatType(f) => f.vec_type(count),
            other => other.into_int_type().vec_type(count),
        };
        // Both operands are read before the result is written: they may share memory with it.
        let value: BasicValueEnum<'ctx> = if spec.op == LaneOp::Splat {
            self.splat(st, ty, a)?.into()
        } else {
            let x = self.load_lanes(st, ty, a)?;
            let y = if spec.op == LaneOp::Not {
                x
            } else if spec.scalar {
                self.splat(st, ty, b)?
            } else {
                self.load_lanes(st, ty, b)?
            };

            if spec.kind == LaneKind::Float {
                self.float_lanes(spec.op, x, y)?
            } else {
                self.int_lanes(spec, x, y)?
            }
        };

        self.null_check(st, dst, jaic::ir::NULL_WRITE)?;

        let p = self.get_ptr(st, dst)?;
        let store = self.builder.build_store(p, value)?;

        store.set_alignment(1).map_err(|e| Error(e.to_string()))?;

        Ok(())
    }

    fn load_lanes(
        &self,
        st: &mut FnState<'ctx>,
        ty: VectorType<'ctx>,
        addr: Val,
    ) -> R<VectorValue<'ctx>> {
        self.null_check(st, addr, jaic::ir::NULL_READ)?;

        let p = self.get_ptr(st, addr)?;
        let load = self.builder.build_load(ty, p, "")?;

        if let Some(inst) = load.as_instruction_value() {
            inst.set_alignment(1).map_err(|e| Error(e.to_string()))?;
        }

        Ok(load.into_vector_value())
    }

    /// Every lane the scalar `v`: inserted into lane 0 of zeros, then shuffled to the rest.
    fn splat(&self, st: &FnState<'ctx>, ty: VectorType<'ctx>, v: Val) -> R<VectorValue<'ctx>> {
        let element = ty.get_element_type();
        let value = self.get(st, v)?;
        let value: BasicValueEnum<'ctx> = match element {
            BasicTypeEnum::IntType(int) => self
                .builder
                .build_int_truncate_or_bit_cast(self.as_int(value)?, int, "")?
                .into(),
            _ => value,
        };
        let i32t = self.ctx.i32_type();
        let zeros = ty.const_zero();
        let one = self
            .builder
            .build_insert_element(zeros, value, i32t.const_zero(), "")?;

        Ok(self.builder.build_shuffle_vector(
            one,
            zeros,
            i32t.vec_type(ty.get_size()).const_zero(),
            "",
        )?)
    }

    fn int_lanes(
        &self,
        spec: LaneSpec,
        x: VectorValue<'ctx>,
        y: VectorValue<'ctx>,
    ) -> R<BasicValueEnum<'ctx>> {
        let b = &self.builder;
        let less = if spec.kind == LaneKind::Signed {
            [
                IntPredicate::SLT,
                IntPredicate::SLE,
                IntPredicate::SGT,
                IntPredicate::SGE,
            ]
        } else {
            [
                IntPredicate::ULT,
                IntPredicate::ULE,
                IntPredicate::UGT,
                IntPredicate::UGE,
            ]
        };
        let [lt, le, gt, ge] = less;
        // A comparison's lanes, widened from `i1` to all ones or zeros.
        let mask = |predicate| -> R<BasicValueEnum<'ctx>> {
            let held = b.build_int_compare(predicate, x, y, "")?;

            Ok(b.build_int_s_extend(held, x.get_type(), "")?.into())
        };
        let pick = |predicate| -> R<BasicValueEnum<'ctx>> {
            let held = b.build_int_compare(predicate, x, y, "")?;

            Ok(b.build_select(held, x, y, "")?)
        };

        Ok(match spec.op {
            LaneOp::Add => b.build_int_add(x, y, "")?.into(),
            LaneOp::Sub => b.build_int_sub(x, y, "")?.into(),
            LaneOp::Mul => b.build_int_mul(x, y, "")?.into(),
            LaneOp::And => b.build_and(x, y, "")?.into(),
            LaneOp::Or => b.build_or(x, y, "")?.into(),
            LaneOp::Xor => b.build_xor(x, y, "")?.into(),
            LaneOp::Not => b.build_not(x, "")?.into(),
            LaneOp::Min => pick(lt)?,
            LaneOp::Max => pick(gt)?,
            LaneOp::Eq => mask(IntPredicate::EQ)?,
            LaneOp::Ne => mask(IntPredicate::NE)?,
            LaneOp::Lt => mask(lt)?,
            LaneOp::Le => mask(le)?,
            LaneOp::Gt => mask(gt)?,
            LaneOp::Ge => mask(ge)?,
            LaneOp::Splat | LaneOp::ToBits | LaneOp::ReduceOr | LaneOp::ReduceAnd => {
                return Err(internal(spec.op));
            }
        })
    }

    fn float_lanes(
        &self,
        op: LaneOp,
        x: VectorValue<'ctx>,
        y: VectorValue<'ctx>,
    ) -> R<BasicValueEnum<'ctx>> {
        let b = &self.builder;
        // The integer vector of the lanes' width, for a comparison's mask.
        let lanes = x.get_type();
        let bits = lanes.get_element_type().into_float_type();
        let mask_lane = if bits == self.ctx.f32_type() {
            self.ctx.i32_type()
        } else {
            self.ctx.i64_type()
        };
        let mask_type = mask_lane.vec_type(lanes.get_size());
        let mask = |predicate| -> R<BasicValueEnum<'ctx>> {
            let held = b.build_float_compare(predicate, x, y, "")?;

            Ok(b.build_int_s_extend(held, mask_type, "")?.into())
        };
        let pick = |predicate| -> R<BasicValueEnum<'ctx>> {
            let held = b.build_float_compare(predicate, x, y, "")?;

            Ok(b.build_select(held, x, y, "")?)
        };

        Ok(match op {
            LaneOp::Add => b.build_float_add(x, y, "")?.into(),
            LaneOp::Sub => b.build_float_sub(x, y, "")?.into(),
            LaneOp::Mul => b.build_float_mul(x, y, "")?.into(),
            LaneOp::Min => pick(FloatPredicate::OLT)?,
            LaneOp::Max => pick(FloatPredicate::OGT)?,
            LaneOp::Eq => mask(FloatPredicate::OEQ)?,
            LaneOp::Ne => mask(FloatPredicate::UNE)?,
            LaneOp::Lt => mask(FloatPredicate::OLT)?,
            LaneOp::Le => mask(FloatPredicate::OLE)?,
            LaneOp::Gt => mask(FloatPredicate::OGT)?,
            LaneOp::Ge => mask(FloatPredicate::OGE)?,
            _ => return Err(internal(op)),
        })
    }
}

fn internal(op: LaneOp) -> Error {
    Error::from(format!(
        "internal compiler error: no vector form of {op:?} on these lanes"
    ))
}
