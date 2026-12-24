//! arm64 (AArch64): operand types, the [`Emit`] trait, the binary encoder's [`Asm`] and the
//! assembly printer [`Text`].
use jaic_object::SymId;

use crate::{Label, Prec};

mod asm;
pub mod block;
mod neon;
pub mod table;
mod text;

pub use asm::Asm;
pub use neon::Neon;
pub use text::Text;

/// A general register: 0 to 30 are `x0` to `x30`; 31 is the stack pointer or the zero register,
/// which the instruction decides (see each method).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Gpr(pub u8);

impl Gpr {
    /// The frame pointer, `x29`.
    pub const FP: Gpr = Gpr(29);
    /// The link register, `x30`.
    pub const LR: Gpr = Gpr(30);
    /// The stack pointer where an instruction takes it, the zero register elsewhere.
    pub const SP: Gpr = Gpr(31);
    /// The zero register where an instruction takes it, the stack pointer elsewhere.
    pub const ZR: Gpr = Gpr(31);
}

/// A float or vector register, `v0` to `v31`, used as `b`, `h`, `s`, `d` or `q` by the method.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Fpr(pub u8);

/// An integer operand size.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Size {
    /// 32 bits (`w`).
    W,
    /// 64 bits (`x`).
    X,
}

/// The width of a memory access in bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Width {
    B1,
    B2,
    B4,
    B8,
    B16,
}

impl Width {
    /// The width in bytes.
    pub fn bytes(self) -> u32 {
        match self {
            Width::B1 => 1,
            Width::B2 => 2,
            Width::B4 => 4,
            Width::B8 => 8,
            Width::B16 => 16,
        }
    }
}

/// A condition code, in hardware order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cond {
    Eq,
    Ne,
    /// Carry set (unsigned higher or same).
    Hs,
    /// Carry clear (unsigned lower).
    Lo,
    Mi,
    Pl,
    Vs,
    Vc,
    Hi,
    Ls,
    Ge,
    Lt,
    Gt,
    Le,
    Al,
    Nv,
}

impl Cond {
    /// The condition that holds when this one does not (not for `Al` and `Nv`).
    #[must_use]
    pub fn negate(self) -> Cond {
        const ALL: [Cond; 16] = [
            Cond::Eq,
            Cond::Ne,
            Cond::Hs,
            Cond::Lo,
            Cond::Mi,
            Cond::Pl,
            Cond::Vs,
            Cond::Vc,
            Cond::Hi,
            Cond::Ls,
            Cond::Ge,
            Cond::Lt,
            Cond::Gt,
            Cond::Le,
            Cond::Al,
            Cond::Nv,
        ];

        ALL[(self as usize) ^ 1]
    }
}

/// How a register offset is extended before it is added.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Extend {
    Uxtw,
    Lsl,
    Sxtw,
    Sxtx,
}

/// A memory operand. The encoder chooses the scaled or unscaled form of an offset.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Mem {
    /// `[base, #disp]`.
    Offset {
        base: Gpr,
        disp: i32,
    },
    /// `[base, index, extend #shift]`; `scaled` shifts by the access size.
    Indexed {
        base: Gpr,
        index: Gpr,
        extend: Extend,
        scaled: bool,
    },
    /// `[base, #disp]!`.
    Pre {
        base: Gpr,
        disp: i32,
    },
    /// `[base], #disp`.
    Post {
        base: Gpr,
        disp: i32,
    },
}

impl Mem {
    /// `[base, #disp]`.
    pub fn offset(base: Gpr, disp: i32) -> Mem {
        Mem::Offset {
            base,
            disp,
        }
    }
}

/// `add` or `sub`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AddSub {
    Add,
    Sub,
}

/// The bitwise operations.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Logic {
    And,
    Orr,
    Eor,
    Ands,
    Bic,
    Orn,
    Eon,
    Bics,
}

/// Shifts and rotates.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ShiftOp {
    Lsl,
    Lsr,
    Asr,
    Ror,
}

/// Scalar float arithmetic of two operands.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FArith {
    Add,
    Sub,
    Mul,
    Div,
    Max,
    Min,
}

/// The rounding of `frint*`: to nearest even, toward minus infinity, toward plus infinity,
/// toward zero, to nearest away from zero, using the current mode (inexact), using the current mode.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Rint {
    N,
    M,
    P,
    Z,
    A,
    X,
    I,
}

/// A `dmb` option.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Barrier {
    /// `ish`: loads and stores.
    Ish,
    /// `ishld`: loads.
    IshLd,
    /// `ishst`: stores.
    IshSt,
}

/// Whether `imm` is a 12-bit `add`/`sub` immediate, optionally shifted left by 12, and which.
///
/// ```
/// use jaic_asm::a64::add_imm_ok;
///
/// assert_eq!(add_imm_ok(4095), Some((4095, false)));
/// assert_eq!(add_imm_ok(0x5000), Some((5, true)));
/// assert_eq!(add_imm_ok(0x1001), None);
/// ```
pub fn add_imm_ok(imm: u64) -> Option<(u16, bool)> {
    if imm < 4096 {
        Some((imm as u16, false))
    } else if imm.trailing_zeros() >= 12 && imm < (1 << 24) {
        Some(((imm >> 12) as u16, true))
    } else {
        None
    }
}

/// Whether a load or store of `width` bytes at `disp` has a form with an immediate: a scaled
/// unsigned 12-bit offset, or an unscaled signed 9-bit one.
///
/// ```
/// use jaic_asm::a64::{Width, load_offset_ok};
///
/// assert!(load_offset_ok(Width::B8, 32760));
/// assert!(load_offset_ok(Width::B8, -256));
/// assert!(!load_offset_ok(Width::B8, 32768));
/// ```
pub fn load_offset_ok(width: Width, disp: i32) -> bool {
    let b = width.bytes() as i32;

    (disp >= 0 && disp % b == 0 && disp / b < 4096) || (-256..256).contains(&disp)
}

/// The `(n, immr, imms)` fields of the bitmask immediate `value` for an operation of `size`, if
/// one exists: a run of ones, rotated, repeated across the register at a power-of-two element size.
///
/// ```
/// use jaic_asm::a64::{Size, logical_imm_ok};
///
/// assert!(logical_imm_ok(Size::X, 0x00ff_00ff_00ff_00ff));
/// assert!(logical_imm_ok(Size::W, 0xffff_fff0));
/// assert!(!logical_imm_ok(Size::X, 0));
/// assert!(!logical_imm_ok(Size::X, 0x1234));
/// ```
pub fn logical_imm_ok(size: Size, value: u64) -> bool {
    logical_imm(size, value).is_some()
}

/// The `(n, immr, imms)` fields that encode the bitmask immediate `value`, if there are some.
pub fn logical_imm(size: Size, value: u64) -> Option<(u8, u8, u8)> {
    let v = match size {
        Size::W => {
            if value >> 32 != 0 {
                return None;
            }

            value | (value << 32)
        }
        Size::X => value,
    };

    if v == 0 || v == !0 {
        return None;
    }

    // The smallest element that repeats to make `v`.
    let mut e = 64u32;

    while e > 2 {
        let half = e / 2;
        let mask = (1u64 << half) - 1;

        if (v & mask) == ((v >> half) & mask) {
            e = half;
        } else {
            break;
        }
    }

    let mask = if e == 64 {
        !0
    } else {
        (1u64 << e) - 1
    };
    let pattern = v & mask;
    let ones = pattern.count_ones();
    let run = if ones == 64 {
        !0
    } else {
        (1u64 << ones) - 1
    };

    for r in 0..e {
        let rotated = if r == 0 {
            pattern
        } else {
            ((pattern >> r) | (pattern << (e - r))) & mask
        };

        if rotated == run {
            // Rotating the run right by `immr` gives the pattern; `rotated` is the pattern rotated
            // right by `r`, so the run is turned back by `e - r`.
            let immr = (e - r) % e;
            let imms = ((((e as i32) * -2) & 0x3f) as u32 | (ones - 1)) as u8;
            let n = u8::from(e == 64);

            return Some((n, immr as u8, imms));
        }
    }

    None
}

/// One instruction of a `mov` of a constant.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MovPiece {
    pub op: MovOp,
    pub imm16: u16,
    /// 0, 16, 32 or 48.
    pub shift: u8,
}

/// `movz`, `movn` or `movk`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MovOp {
    Z,
    N,
    K,
}

/// The instructions of a `mov` of a constant: at most four, in place (no allocation), read as a
/// slice.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MovSequence {
    pieces: [MovPiece; 4],
    len: u8,
}

impl MovSequence {
    fn push(&mut self, piece: MovPiece) {
        self.pieces[self.len as usize] = piece;
        self.len += 1;
    }
}

impl std::ops::Deref for MovSequence {
    type Target = [MovPiece];

    fn deref(&self) -> &[MovPiece] {
        &self.pieces[..self.len as usize]
    }
}

impl IntoIterator for MovSequence {
    type IntoIter = std::iter::Take<std::array::IntoIter<MovPiece, 4>>;
    type Item = MovPiece;

    fn into_iter(self) -> Self::IntoIter {
        self.pieces.into_iter().take(self.len as usize)
    }
}

/// The `movz`/`movn`/`movk` sequence that builds `imm` in a register of `size`: at most four
/// instructions (two for `W`), the first `movz` or `movn`.
///
/// ```
/// use jaic_asm::a64::{MovOp, Size, mov_sequence};
///
/// assert_eq!(mov_sequence(Size::X, 0).len(), 1);
/// assert_eq!(mov_sequence(Size::X, u64::MAX)[0].op, MovOp::N);
/// assert_eq!(mov_sequence(Size::X, 0x1234_0000_5678).len(), 2);
/// ```
pub fn mov_sequence(size: Size, imm: u64) -> MovSequence {
    let count = if size == Size::X {
        4
    } else {
        2
    };
    let hw: [u16; 4] = std::array::from_fn(|i| (imm >> (16 * i)) as u16);
    let hw = &hw[..count];
    let zeros = hw.iter().filter(|&&h| h == 0).count();
    let ones = hw.iter().filter(|&&h| h == 0xffff).count();
    let invert = ones > zeros;
    let fill = if invert {
        0xffff
    } else {
        0
    };
    let first = if invert {
        MovOp::N
    } else {
        MovOp::Z
    };
    let mut out = MovSequence {
        pieces: [MovPiece {
            op: first,
            imm16: 0,
            shift: 0,
        }; 4],
        len: 0,
    };

    for (i, &h) in hw.iter().enumerate() {
        if h == fill {
            continue;
        }

        let shift = (i * 16) as u8;

        if out.len == 0 {
            out.push(MovPiece {
                op: first,
                imm16: if invert {
                    !h
                } else {
                    h
                },
                shift,
            });
        } else {
            out.push(MovPiece {
                op: MovOp::K,
                imm16: h,
                shift,
            });
        }
    }

    if out.len == 0 {
        out.push(MovPiece {
            op: first,
            imm16: 0,
            shift: 0,
        });
    }

    out
}

/// What an arm64 emitter is asked to do. Every method emits exactly one instruction (`mov_imm`:
/// up to four, `sub_sp_patchable`: two), in the order called, and never fails; an operand the
/// form cannot encode is a precondition violation checked by `debug_assert!`. The lowering checks
/// operands with [`add_imm_ok`], [`logical_imm_ok`] and [`load_offset_ok`].
///
/// Register 31 is the stack pointer in `mov_rr`, `add_sub_ri`, the base of a [`Mem`], and the
/// destination or first source of `add_sub_rr` when `flags` is false; the zero register elsewhere.
pub trait Emit: crate::Code {
    // moves
    fn mov_rr(&mut self, size: Size, dst: Gpr, src: Gpr);
    fn mov_imm(&mut self, size: Size, dst: Gpr, imm: u64);

    // memory
    /// A zero-extending load of 1, 2, 4 or 8 bytes.
    fn load(&mut self, width: Width, dst: Gpr, mem: &Mem);

    /// A sign-extending load of 1, 2 or 4 bytes into `to`.
    fn load_signed(&mut self, width: Width, to: Size, dst: Gpr, mem: &Mem);

    fn store(&mut self, width: Width, src: Gpr, mem: &Mem);
    fn ldp(&mut self, size: Size, a: Gpr, b: Gpr, mem: &Mem);
    fn stp(&mut self, size: Size, a: Gpr, b: Gpr, mem: &Mem);

    /// A float or 16-byte vector load (`s`, `d` or `q` register).
    fn fload(&mut self, width: Width, dst: Fpr, mem: &Mem);

    fn fstore(&mut self, width: Width, src: Fpr, mem: &Mem);
    // integer
    fn add_sub_rr(&mut self, op: AddSub, flags: bool, size: Size, dst: Gpr, a: Gpr, b: Gpr);

    /// `b` shifted left by `shift` first.
    #[allow(
        clippy::too_many_arguments,
        reason = "one operand per field of the instruction"
    )]
    fn add_sub_rr_lsl(
        &mut self,
        op: AddSub,
        flags: bool,
        size: Size,
        dst: Gpr,
        a: Gpr,
        b: Gpr,
        shift: u8,
    );

    /// `imm` is 12 bits, shifted left by 12 when `shifted` (see [`add_imm_ok`]).
    #[allow(
        clippy::too_many_arguments,
        reason = "one operand per field of the instruction"
    )]
    fn add_sub_ri(
        &mut self,
        op: AddSub,
        flags: bool,
        size: Size,
        dst: Gpr,
        a: Gpr,
        imm: u16,
        shifted: bool,
    );

    fn logic_rr(&mut self, op: Logic, size: Size, dst: Gpr, a: Gpr, b: Gpr);

    /// `imm` must satisfy [`logical_imm_ok`].
    fn logic_ri(&mut self, op: Logic, size: Size, dst: Gpr, a: Gpr, imm: u64);

    /// `dst = acc + a * b`, and `acc - a * b`.
    fn madd(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr, acc: Gpr);

    fn msub(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr, acc: Gpr);
    fn sdiv(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr);
    fn udiv(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr);

    /// The high 64 bits of the 128-bit product.
    fn umulh(&mut self, dst: Gpr, a: Gpr, b: Gpr);

    fn smulh(&mut self, dst: Gpr, a: Gpr, b: Gpr);
    fn shift_rr(&mut self, op: ShiftOp, size: Size, dst: Gpr, a: Gpr, b: Gpr);
    fn shift_ri(&mut self, op: ShiftOp, size: Size, dst: Gpr, a: Gpr, amount: u8);

    /// Bitfield moves, the base of the zero- and sign-extensions.
    fn ubfm(&mut self, size: Size, dst: Gpr, src: Gpr, immr: u8, imms: u8);

    fn sbfm(&mut self, size: Size, dst: Gpr, src: Gpr, immr: u8, imms: u8);
    fn extr(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr, lsb: u8);
    fn clz(&mut self, size: Size, dst: Gpr, src: Gpr);
    fn rbit(&mut self, size: Size, dst: Gpr, src: Gpr);

    /// Reverses the bytes of the whole register.
    fn rev(&mut self, size: Size, dst: Gpr, src: Gpr);

    /// Reverses the bytes of each halfword.
    fn rev16(&mut self, size: Size, dst: Gpr, src: Gpr);

    fn csel(&mut self, size: Size, cond: Cond, dst: Gpr, a: Gpr, b: Gpr);
    fn cset(&mut self, size: Size, cond: Cond, dst: Gpr);
    // control
    fn b(&mut self, to: Label);
    fn b_cond(&mut self, cond: Cond, to: Label);
    fn cbz(&mut self, size: Size, r: Gpr, to: Label);
    fn cbnz(&mut self, size: Size, r: Gpr, to: Label);
    fn tbz(&mut self, r: Gpr, bit: u8, to: Label);
    fn tbnz(&mut self, r: Gpr, bit: u8, to: Label);

    /// `adr dst, to`: the address of a label within 1 MiB.
    fn adr(&mut self, dst: Gpr, to: Label);

    fn br(&mut self, r: Gpr);
    fn blr(&mut self, r: Gpr);
    fn bl_sym(&mut self, sym: SymId);
    fn ret(&mut self);

    /// `adrp dst, sym+addend` then `add dst, dst, :lo12:sym+addend`: two instructions.
    fn adrp_add_sym(&mut self, dst: Gpr, sym: SymId, addend: i32);

    /// `adrp dst, :got:sym` then `ldr dst, [dst, :got_lo12:sym]`: two instructions.
    fn adrp_ldr_got(&mut self, dst: Gpr, sym: SymId);

    /// `sub sp, sp, #size` as two instructions (`size >> 12` shifted, then `size & 0xfff`); returns
    /// the token for [`Code::patch_frame`].
    fn sub_sp_patchable(&mut self) -> u32;

    // scalar float
    fn fmov_rr(&mut self, p: Prec, dst: Fpr, src: Fpr);
    fn fmov_to_gpr(&mut self, p: Prec, dst: Gpr, src: Fpr);
    fn fmov_from_gpr(&mut self, p: Prec, dst: Fpr, src: Gpr);
    fn farith(&mut self, op: FArith, p: Prec, dst: Fpr, a: Fpr, b: Fpr);
    fn fsqrt(&mut self, p: Prec, dst: Fpr, src: Fpr);
    fn fneg(&mut self, p: Prec, dst: Fpr, src: Fpr);
    fn fabs(&mut self, p: Prec, dst: Fpr, src: Fpr);
    fn frint(&mut self, mode: Rint, p: Prec, dst: Fpr, src: Fpr);
    fn fcmp(&mut self, p: Prec, a: Fpr, b: Fpr);

    /// `dst = a * b + c`.
    fn fmadd(&mut self, p: Prec, dst: Fpr, a: Fpr, b: Fpr, c: Fpr);

    fn fcsel(&mut self, p: Prec, cond: Cond, dst: Fpr, a: Fpr, b: Fpr);

    /// Converts a `from` float to the other precision.
    fn fcvt(&mut self, from: Prec, dst: Fpr, src: Fpr);

    fn scvtf(&mut self, size: Size, p: Prec, dst: Fpr, src: Gpr);
    fn ucvtf(&mut self, size: Size, p: Prec, dst: Fpr, src: Gpr);
    fn fcvtzs(&mut self, p: Prec, size: Size, dst: Gpr, src: Fpr);
    fn fcvtzu(&mut self, p: Prec, size: Size, dst: Gpr, src: Fpr);
    // atomics and barriers
    fn ldxr(&mut self, width: Width, dst: Gpr, base: Gpr);
    fn stxr(&mut self, width: Width, status: Gpr, src: Gpr, base: Gpr);
    fn ldaxr(&mut self, width: Width, dst: Gpr, base: Gpr);
    fn stlxr(&mut self, width: Width, status: Gpr, src: Gpr, base: Gpr);
    fn ldar(&mut self, width: Width, dst: Gpr, base: Gpr);
    fn stlr(&mut self, width: Width, src: Gpr, base: Gpr);
    fn dmb(&mut self, kind: Barrier);
    // machine instructions
    fn yield_(&mut self);

    /// `isb`: later instructions start after everything before has finished.
    fn isb(&mut self);

    /// `mrs dst, cntvct_el0`.
    fn mrs_cntvct(&mut self, dst: Gpr);

    fn brk(&mut self, imm: u16);

    /// Instructions already encoded, placed as they are (an `#asm ARM64` block).
    fn verbatim(&mut self, words: &[u32]);

    fn nop(&mut self);

    /// `cnt v.8b`, then `addv b, v.8b`: a population count of a 64-bit value moved into `src`.
    fn cnt_8b(&mut self, dst: Fpr, src: Fpr);

    fn addv_8b(&mut self, dst: Fpr, src: Fpr);

    // vectors: all 128 bits, in lanes of 1, 2, 4 or 8 bytes
    /// `dst = a op b` on lanes of `lane` bytes; see [`Neon`] for the sizes each operation takes.
    fn neon(&mut self, op: Neon, lane: u8, dst: Fpr, a: Fpr, b: Fpr);

    /// `not dst.16b, src.16b`.
    fn neon_not(&mut self, dst: Fpr, src: Fpr);

    /// The low `lane` bytes of `src` in every lane.
    fn neon_dup(&mut self, lane: u8, dst: Fpr, src: Gpr);

    /// Lane 0 of `src`, of 4 or 8 bytes, in every lane.
    fn neon_dup_lane(&mut self, lane: u8, dst: Fpr, src: Fpr);

    /// 64-bit lane `index` (0 or 1) of `src`.
    fn neon_umov_d(&mut self, dst: Gpr, src: Fpr, index: u8);

    /// Sets 64-bit lane `index` of `dst`, keeping the other.
    fn neon_ins_d(&mut self, dst: Fpr, index: u8, src: Gpr);

    /// `dst[i] = indices[i] < 16 ? table[indices[i]] : 0`, on 16 bytes.
    fn neon_tbl(&mut self, dst: Fpr, table: Fpr, indices: Fpr);

    /// Each byte of `src` shifted right by 7 with its sign: all ones or zeros.
    fn neon_sign_bytes(&mut self, dst: Fpr, src: Fpr);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitmask_immediates_match_known_encodings() {
        // 0x5555555555555555: element 2, one bit set.
        assert_eq!(
            logical_imm(Size::X, 0x5555_5555_5555_5555),
            Some((0, 0, 0b11_1100))
        );
        // 0xff: element 64, eight ones.
        assert_eq!(logical_imm(Size::X, 0xff), Some((1, 0, 7)));
        // 0xffff_fff0 in a w register: 28 ones rotated right by 28.
        assert_eq!(logical_imm(Size::W, 0xffff_fff0), Some((0, 28, 27)));
        // 0x00ff00ff00ff00ff: element 16, eight ones.
        assert_eq!(
            logical_imm(Size::X, 0x00ff_00ff_00ff_00ff),
            Some((0, 0, 0b10_0111))
        );
        assert_eq!(logical_imm(Size::X, 0xf000_0000_0000_000f), Some((1, 4, 7)));
        assert_eq!(logical_imm(Size::X, 1 << 63), Some((1, 1, 0)));
    }

    #[test]
    fn values_without_a_bitmask_form_are_refused() {
        for v in [0, u64::MAX, 0x1234, 0b101, 0x0101_0102_0101_0101] {
            assert!(!logical_imm_ok(Size::X, v), "{v:#x}");
        }

        assert!(!logical_imm_ok(Size::W, 1 << 32));
    }

    #[test]
    fn constants_are_built_with_the_fewest_instructions() {
        let seq = |v| mov_sequence(Size::X, v).to_vec();

        assert_eq!(
            seq(0),
            [MovPiece {
                op: MovOp::Z,
                imm16: 0,
                shift: 0
            }]
        );
        assert_eq!(
            seq(u64::MAX),
            [MovPiece {
                op: MovOp::N,
                imm16: 0,
                shift: 0
            }]
        );
        assert_eq!(
            seq(0xffff_ffff_ffff_1234)[0],
            MovPiece {
                op: MovOp::N,
                imm16: !0x1234,
                shift: 0
            }
        );
        assert_eq!(seq(0xffff_1234_ffff_ffff).len(), 1);
        assert_eq!(seq(0xffff_1234_ffff_5678).len(), 2);
        assert_eq!(seq(0x1111_2222_3333_4444).len(), 4);
        assert_eq!(mov_sequence(Size::W, 0xffff_0000).len(), 1);
    }

    #[test]
    fn conditions_negate_by_the_low_bit() {
        assert_eq!(Cond::Eq.negate(), Cond::Ne);
        assert_eq!(Cond::Ge.negate(), Cond::Lt);
        assert_eq!(Cond::Hi.negate(), Cond::Ls);
    }
}
