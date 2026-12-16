//! `AArch64`: NEON `tbl`. SVE and SVE2 have no entry yet: NEON runs on every SVE machine, and
//! the 16-byte table form is what `byte_lookup` needs. A scalable-vector path would test
//! `Feature::Sve` here before the NEON one.

use inkwell::values::{BasicMetadataValueEnum, BasicValue, PointerValue, VectorValue};
use jaic::ir::ArmSha;

use super::features::{Family, Feature};
use super::{Cx, R};

pub(super) fn byte_lookup<'ctx>(
    cx: &Cx<'_, 'ctx>,
    width: u8,
    dst: PointerValue<'ctx>,
    table: VectorValue<'ctx>,
    idx: PointerValue<'ctx>,
) -> R<bool> {
    if cx.target.family != Family::Aarch64 || !cx.target.has(Feature::Neon) {
        return Ok(false);
    }

    let ty = cx.ctx.i8_type().vec_type(16);

    // tbl already gives 0 for an index of 16 or more.
    cx.map_blocks(width, 16, idx, dst, |indices| {
        cx.call(
            "llvm.aarch64.neon.tbl1",
            &[ty.into()],
            &[table.into(), indices.into()],
        )
    })?;
    Ok(true)
}

/// An Arm SHA instruction on the values at `ptrs` (destination, then the operands): the
/// instruction itself when the function has `sha2` (SHA-1, SHA-256) or `sha3` (SHA-512).
pub(super) fn sha<'ctx>(cx: &Cx<'_, 'ctx>, op: ArmSha, ptrs: &[PointerValue<'ctx>]) -> R<bool> {
    let feature = if op.feature() == "sha3" {
        Feature::Sha3
    } else {
        Feature::Sha2
    };

    if cx.target.family != Family::Aarch64 || !cx.target.has(feature) {
        return Ok(false);
    }

    let name = match op {
        ArmSha::Sha1c => "llvm.aarch64.crypto.sha1c",
        ArmSha::Sha1p => "llvm.aarch64.crypto.sha1p",
        ArmSha::Sha1m => "llvm.aarch64.crypto.sha1m",
        ArmSha::Sha1h => "llvm.aarch64.crypto.sha1h",
        ArmSha::Sha1su0 => "llvm.aarch64.crypto.sha1su0",
        ArmSha::Sha1su1 => "llvm.aarch64.crypto.sha1su1",
        ArmSha::Sha256h => "llvm.aarch64.crypto.sha256h",
        ArmSha::Sha256h2 => "llvm.aarch64.crypto.sha256h2",
        ArmSha::Sha256su0 => "llvm.aarch64.crypto.sha256su0",
        ArmSha::Sha256su1 => "llvm.aarch64.crypto.sha256su1",
        ArmSha::Sha512h => "llvm.aarch64.crypto.sha512h",
        ArmSha::Sha512h2 => "llvm.aarch64.crypto.sha512h2",
        ArmSha::Sha512su0 => "llvm.aarch64.crypto.sha512su0",
        ArmSha::Sha512su1 => "llvm.aarch64.crypto.sha512su1",
    };
    let lanes = if op.feature() == "sha3" {
        cx.ctx.i64_type().vec_type(2)
    } else {
        cx.ctx.i32_type().vec_type(4)
    };
    // The operands that are a 32-bit scalar rather than a vector.
    let scalar = |i: usize| {
        matches!(
            (op, i),
            (ArmSha::Sha1c | ArmSha::Sha1p | ArmSha::Sha1m, 1) | (ArmSha::Sha1h, 0)
        )
    };
    let mut args: Vec<BasicMetadataValueEnum<'ctx>> = Vec::with_capacity(3);

    for (i, &p) in ptrs[1..=op.sources()].iter().enumerate() {
        if scalar(i) {
            let load = cx.builder.build_load(cx.ctx.i32_type(), p, "")?;

            if let Some(inst) = load.as_instruction_value() {
                let _ = inst.set_alignment(1);
            }

            args.push(load.into());
        } else {
            args.push(
                cx.builder
                    .build_bit_cast(cx.load_bytes(p, 16)?, lanes, "")?
                    .into(),
            );
        }
    }

    let result = cx.call(name, &[], &args)?;

    if op == ArmSha::Sha1h {
        cx.store_bytes(ptrs[0], result)?;
    } else {
        let bytes = cx.ctx.i8_type().vec_type(16);

        cx.store_bytes(ptrs[0], cx.builder.build_bit_cast(result, bytes, "")?)?;
    }

    Ok(true)
}
