//! The bytes of a built `#asm` block, for the backends to place where the block is.
use jaic_isa::x64::block::Block;

use super::table::{Names, encode, text_named};

/// `vzeroupper`.
const ZERO_UPPER: [u8; 3] = [0xc5, 0xf8, 0x77];

/// The block's instructions: the context loads, the lines and the context stores.
///
/// The caller puts each register operand in its slot's register before these bytes and takes
/// it from there after. `has_avx` says the surrounding function is compiled for AVX: otherwise
/// a block that writes a `ymm` or `zmm` register clears the upper halves before it ends, so
/// the code after it pays no transition penalty.
#[must_use]
pub fn bytes(block: &Block, has_avx: bool) -> Vec<u8> {
    let mut out: Vec<u8> = block
        .prologue
        .iter()
        .chain(&block.body)
        .chain(&block.epilogue)
        .flat_map(|op| encode(&op.insn()))
        .collect();

    if block.wide && !has_avx {
        out.extend(ZERO_UPPER);
    }

    out
}

/// [`bytes`] as Intel-syntax lines, with the registers `names` answers for written its way:
/// for a backend that lets its own allocator choose them.
#[must_use]
pub fn text(block: &Block, has_avx: bool, names: &Names<'_>) -> String {
    let mut lines: Vec<String> = block
        .prologue
        .iter()
        .chain(&block.body)
        .chain(&block.epilogue)
        .map(|op| text_named(&op.insn(), names))
        .collect();

    if block.wide && !has_avx {
        lines.push("vzeroupper".to_owned());
    }

    lines.join("\n")
}
