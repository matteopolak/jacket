//! The portable lowering: plain LLVM IR that works on every target and is the reference for
//! what the target-specific backends must compute.

use inkwell::IntPredicate;
use inkwell::values::{BasicValueEnum, IntValue, PointerValue, VectorValue};

use super::{Cx, R};

/// `ByteLookup` one lane at a time (`extractelement`/`select`/`insertelement`).
pub(super) fn byte_lookup<'ctx>(
    cx: &Cx<'_, 'ctx>,
    width: u8,
    dst: PointerValue<'ctx>,
    table: VectorValue<'ctx>,
    idx: PointerValue<'ctx>,
) -> R<bool> {
    let b = cx.builder;
    let i8t = cx.ctx.i8_type();
    let i32t = cx.ctx.i32_type();
    let zero = i8t.const_zero();

    cx.map_blocks(width, 16, idx, dst, |indices| {
        let mut out = i8t.vec_type(16).get_undef();

        for lane in 0..16u64 {
            let at = i32t.const_int(lane, false);
            let i = b.build_extract_element(indices, at, "")?.into_int_value();
            let in_range =
                b.build_int_compare(IntPredicate::ULT, i, i8t.const_int(16, false), "")?;
            let sel = b.build_and(i, i8t.const_int(15, false), "")?;
            let sel = b.build_int_z_extend(sel, i32t, "")?;
            let v = b.build_extract_element(table, sel, "")?.into_int_value();
            let v = b.build_select(in_range, v, zero, "")?.into_int_value();

            out = b.build_insert_element(out, v, at, "")?;
        }

        Ok(BasicValueEnum::from(out))
    })?;
    Ok(true)
}

/// `SignMask` as a vector compare and a bitcast of the `<N x i1>` to `iN`.
pub(super) fn sign_mask<'ctx>(
    cx: &Cx<'_, 'ctx>,
    width: u8,
    src: PointerValue<'ctx>,
) -> R<IntValue<'ctx>> {
    let b = cx.builder;
    let v = cx.load_bytes(src, u32::from(width))?;
    let zero = cx.ctx.i8_type().vec_type(u32::from(width)).const_zero();
    let neg = b.build_int_compare(IntPredicate::SLT, v, zero, "")?;
    let bits = cx
        .ctx
        .custom_width_int_type(std::num::NonZeroU32::new(u32::from(width)).ok_or("zero width")?)?;
    let mut packed = b.build_bit_cast(neg, bits, "")?.into_int_value();

    // A big-endian target bitcasts lane 0 of `<N x i1>` to the top bit of the integer.
    if cx.target.big_endian {
        packed = cx
            .call("llvm.bitreverse", &[bits.into()], &[packed.into()])?
            .into_int_value();
    }

    Ok(b.build_int_z_extend_or_bit_cast(packed, cx.ctx.i64_type(), "")?)
}

#[cfg(test)]
mod tests {
    use inkwell::context::Context;
    use jaic::abi::Arch;

    use super::*;
    use crate::simd::Target;

    /// The IR `sign_mask` of 16 bytes makes for a target of `arch`.
    fn sign_mask_ir(arch: Arch) -> String {
        let context = Context::create();
        let module = context.create_module("sign_mask");
        let builder = context.create_builder();
        let pointer = context.ptr_type(inkwell::AddressSpace::default());
        let function = module.add_function(
            "probe",
            context.i64_type().fn_type(&[pointer.into()], false),
            None,
        );

        builder.position_at_end(context.append_basic_block(function, "entry"));
        let target = Target::resolve(arch, "", "");
        let cx = Cx {
            ctx: &context,
            builder: &builder,
            module: &module,
            target: &target,
        };
        let source = function.get_nth_param(0).unwrap().into_pointer_value();
        let mask = sign_mask(&cx, 16, source).ok().expect("sign_mask lowers");

        builder.build_return(Some(&mask)).unwrap();

        module.print_to_string().to_string()
    }

    #[test]
    fn a_big_endian_target_numbers_the_mask_bits_from_lane_zero() {
        assert!(sign_mask_ir(Arch::S390x).contains("llvm.bitreverse.i16"));
        assert!(sign_mask_ir(Arch::PowerPc64).contains("llvm.bitreverse.i16"));
        assert!(!sign_mask_ir(Arch::X86_64).contains("bitreverse"));
        assert!(!sign_mask_ir(Arch::Aarch64).contains("bitreverse"));
    }
}
