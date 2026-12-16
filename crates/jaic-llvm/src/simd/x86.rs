//! x86-64: `pshufb` in its 128, 256 (AVX2) and 512-bit (AVX-512BW) forms, and the SHA
//! extension instructions.

use inkwell::values::{BasicMetadataValueEnum, PointerValue, VectorValue};
use jaic::ir::X86Sha;

use super::features::{Family, Feature};
use super::{Cx, R};

/// The widest `pshufb` the target has for `width` bytes: the block size and the LLVM intrinsic.
fn pshufb(cx: &Cx<'_, '_>, width: u8) -> Option<(u32, &'static str)> {
    let has = |f| cx.target.has(f);

    if width >= 64 && has(Feature::Avx512bw) {
        Some((64, "llvm.x86.avx512.pshuf.b.512"))
    } else if width >= 32 && has(Feature::Avx2) {
        Some((32, "llvm.x86.avx2.pshuf.b"))
    } else if has(Feature::Ssse3) {
        Some((16, "llvm.x86.ssse3.pshuf.b.128"))
    } else {
        None
    }
}

pub(super) fn byte_lookup<'ctx>(
    cx: &Cx<'_, 'ctx>,
    width: u8,
    dst: PointerValue<'ctx>,
    table: VectorValue<'ctx>,
    idx: PointerValue<'ctx>,
) -> R<bool> {
    if cx.target.family != Family::X86 {
        return Ok(false);
    }

    let Some((chunk, intrinsic)) = pshufb(cx, width) else {
        return Ok(false);
    };
    // pshufb looks up within each 16-byte lane, so the table is repeated per lane.
    let table = cx.repeat_table(table, chunk)?;
    let ty = cx.ctx.i8_type().vec_type(chunk);

    cx.map_blocks(width, chunk, idx, dst, |indices| {
        // pshufb zeroes on the top bit only; a saturating add of 0x70 sets it for every index
        // of 16 or more and leaves 0..15 alone.
        let sat = cx.call(
            "llvm.uadd.sat",
            &[ty.into()],
            &[indices.into(), cx.splat(chunk, 0x70).into()],
        )?;
        cx.call(intrinsic, &[], &[table.into(), sat.into()])
    })?;
    Ok(true)
}

/// A SHA extension instruction on the 16-byte values at `ptrs` (destination, then the sources):
/// the instruction itself when the function has the `sha` feature.
pub(super) fn sha<'ctx>(cx: &Cx<'_, 'ctx>, op: X86Sha, ptrs: &[PointerValue<'ctx>]) -> R<bool> {
    if cx.target.family != Family::X86 || !cx.target.has(Feature::Sha) {
        return Ok(false);
    }

    let name = match op {
        X86Sha::Sha1Rnds4(_) => "llvm.x86.sha1rnds4",
        X86Sha::Sha1Nexte => "llvm.x86.sha1nexte",
        X86Sha::Sha1Msg1 => "llvm.x86.sha1msg1",
        X86Sha::Sha1Msg2 => "llvm.x86.sha1msg2",
        X86Sha::Sha256Rnds2 => "llvm.x86.sha256rnds2",
        X86Sha::Sha256Msg1 => "llvm.x86.sha256msg1",
        X86Sha::Sha256Msg2 => "llvm.x86.sha256msg2",
    };
    let words = cx.ctx.i32_type().vec_type(4);
    let bytes = cx.ctx.i8_type().vec_type(16);
    let mut args: Vec<BasicMetadataValueEnum<'ctx>> = Vec::with_capacity(4);

    for &p in &ptrs[1..=op.sources()] {
        let v = cx
            .builder
            .build_bit_cast(cx.load_bytes(p, 16)?, words, "")?;

        args.push(v.into());
    }

    if let X86Sha::Sha1Rnds4(function) = op {
        args.push(
            cx.ctx
                .i8_type()
                .const_int(u64::from(function & 3), false)
                .into(),
        );
    }

    let result = cx.call(name, &[], &args)?;
    let result = cx.builder.build_bit_cast(result, bytes, "")?;

    cx.store_bytes(ptrs[0], result)?;
    Ok(true)
}
