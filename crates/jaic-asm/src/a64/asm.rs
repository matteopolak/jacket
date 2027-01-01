//! The binary encoder (part A2): `impl Emit for Asm`, written from the Arm Architecture Reference
//! Manual and checked against `llvm-mc` fixtures (`tests/a64_fixtures.rs`). Integer data
//! processing, loads, stores and addresses take their bits from the generated encodings, through the rows of `jaic_isa::a64`.
//!
//! Where the trait leaves a choice, the encoder follows what [`Text`](super::Text) prints, so the
//! two emitters mean the same instruction: register 31 is `sp` or `xzr` exactly as `Text` names
//! it, a load offset takes the scaled form when it can and the unscaled one otherwise, and
//! `add`/`sub` with `sp` as an operand use the extended-register form the assembler picks.
use jaic_isa::a64::{self as isa, Access, BitOp, Code as Encoding, Pair};
use jaic_object::{RelocKind, SymId};

use super::{
    AddSubOp, Barrier, BitmaskOp, Cond, Emit, Extend, FArith, Fpr, Gpr, LogicOp, Mem, Neon, Rint,
    ShiftOp, Size, Width, mov_sequence,
};
use crate::{AsmError, Code, CodeBuf, FixupKind, Label, Prec, Product};

/// The arm64 encoder: writes machine code into its [`CodeBuf`].
///
/// ```
/// use jaic_asm::Code;
/// use jaic_asm::a64::{Asm, Emit, Gpr, Size};
///
/// let mut a = Asm::default();
/// a.mov_imm(Size::X, Gpr(0), 42);
/// a.ret();
/// assert_eq!(
///     a.buf.bytes(),
///     [0x40, 0x05, 0x80, 0xd2, 0xc0, 0x03, 0x5f, 0xd6]
/// );
/// ```
#[derive(Default)]
pub struct Asm {
    /// The bytes, labels and relocations written so far.
    pub buf: CodeBuf,
}

/// The register field of `r`.
fn r(g: Gpr) -> u32 {
    debug_assert!(g.0 < 32, "register {} does not exist", g.0);
    u32::from(g.0) & 31
}

/// The register field of a float register.
fn v(f: Fpr) -> u32 {
    debug_assert!(f.0 < 32, "register v{} does not exist", f.0);
    u32::from(f.0) & 31
}

/// The extend field of a register-offset load or store.
const OPTION: u32 = 0b111 << 13;

/// The `sf` bit.
fn sf(size: Size) -> u32 {
    match size {
        Size::X => 1 << 31,
        Size::W => 0,
    }
}

/// The `type` field of a scalar float instruction, in place.
fn ftype(p: Prec) -> u32 {
    match p {
        Prec::F32 => 0,
        Prec::F64 => 1 << 22,
    }
}

impl Asm {
    fn word(&mut self, w: u32) {
        self.buf.put_u32(w);
    }

    /// A load or store of the register in field `rt`, in the form that `mem` takes.
    fn mem_op(&mut self, row: &Access, rt: u32, mem: Mem) {
        let near = |code: Encoding, base: Gpr, disp: i32| {
            debug_assert!((-256..256).contains(&disp), "offset {disp} has no form");
            code.bits | (((disp as u32) & 0x1ff) << 12) | (r(base) << 5) | rt
        };
        let word = match mem {
            Mem::Offset {
                base,
                disp,
            } => {
                let mask = (1i32 << row.scale) - 1;
                let units = disp >> row.scale;

                if disp >= 0 && disp & mask == 0 && units < 4096 {
                    row.scaled.bits | ((units as u32) << 10) | (r(base) << 5) | rt
                } else {
                    near(row.unscaled, base, disp)
                }
            }
            Mem::Pre {
                base,
                disp,
            } => near(row.pre, base, disp),
            Mem::Post {
                base,
                disp,
            } => near(row.post, base, disp),
            Mem::Indexed {
                base,
                index,
                extend,
                scaled,
            } => {
                let option: u32 = match extend {
                    Extend::Uxtw => 0b010,
                    Extend::Lsl => 0b011,
                    Extend::Sxtw => 0b110,
                    Extend::Sxtx => 0b111,
                };
                // A byte access spells its shift `#0` and that sets S.
                let shifted = u32::from(scaled || row.scale == 0);
                // The byte rows have the field filled in for `lsl`.
                let fixed = row.register.bits & !OPTION;

                fixed | (r(index) << 16) | (option << 13) | (shifted << 12) | (r(base) << 5) | rt
            }
        };

        self.word(word);
    }

    /// `ldp` or `stp`.
    fn pair_op(&mut self, row: &Pair, a: Gpr, b: Gpr, mem: Mem) {
        let (code, base, disp) = match mem {
            Mem::Offset {
                base,
                disp,
            } => (row.offset, base, disp),
            Mem::Pre {
                base,
                disp,
            } => (row.pre, base, disp),
            Mem::Post {
                base,
                disp,
            } => (row.post, base, disp),
            Mem::Indexed {
                ..
            } => {
                debug_assert!(false, "a register pair has no indexed form");
                return;
            }
        };

        debug_assert!(
            disp & ((1 << row.scale) - 1) == 0 && (-64..64).contains(&(disp >> row.scale)),
            "pair offset {disp} has no form"
        );
        let offset = (((disp >> row.scale) as u32) & 0x7f) << 15;

        self.word(code.bits | offset | (r(b) << 10) | (r(base) << 5) | r(a));
    }

    /// `add`/`sub` of two registers. With no `shift`, register 31 is `sp` as an operand `Text`
    /// names `sp`, which takes the extended-register form; with one, it is the zero register.
    fn addsub_reg(&mut self, op: AddSubOp, size: Size, d: Gpr, a: Gpr, b: Gpr, shift: Option<u8>) {
        match shift {
            None if a.0 == 31 || (d.0 == 31 && !op.sets_flags()) => {
                // `uxtx` or `uxtw`: the register as it is.
                let option = if size == Size::X {
                    0b011
                } else {
                    0b010
                };

                self.dn(op.extended(size), d, a, (r(b) << 16) | (option << 13));
            }
            _ => {
                let shift = u32::from(shift.unwrap_or(0));

                debug_assert!(shift < size.bits());
                self.dn(op.shifted(size), d, a, (r(b) << 16) | (shift << 10));
            }
        }
    }

    /// An instruction of a row: `d` and `n` in their fields, `rest` the other operands.
    fn dn(&mut self, code: Encoding, d: Gpr, n: Gpr, rest: u32) {
        self.word(code.bits | rest | (r(n) << 5) | r(d));
    }

    /// `d, n, m`.
    fn dnm(&mut self, code: Encoding, d: Gpr, n: Gpr, m: Gpr) {
        self.dn(code, d, n, r(m) << 16);
    }

    /// A conditional-branch style instruction with a label in bits 5 and up.
    fn branch(&mut self, word: u32, to: Label, kind: FixupKind) {
        let at = self.buf.pos();

        self.word(word);
        self.buf.fixup(at, to, kind);
    }

    /// `ldxr` and its relatives: `base` is the opcode with the size field clear.
    fn exclusive(&mut self, base: u32, width: Width, rs: u32, rt: Gpr, rn: Gpr) {
        debug_assert_ne!(width, Width::B16);
        self.word(
            base | (width.bytes().trailing_zeros() << 30) | (rs << 16) | (r(rn) << 5) | r(rt),
        );
    }

    fn fp2(&mut self, base: u32, p: Prec, dst: Fpr, src: Fpr) {
        self.word(base | ftype(p) | (v(src) << 5) | v(dst));
    }
}

impl Code for Asm {
    fn pos(&self) -> u32 {
        self.buf.pos()
    }

    fn label(&mut self) -> Label {
        self.buf.label()
    }

    fn bind(&mut self, label: Label) {
        self.buf.bind(label);
    }

    fn patch_frame(&mut self, token: u32, size: u32) {
        assert!(size < 1 << 24, "an arm64 frame is at most 16 MiB");
        let high = self.buf.read_u32(token) & !(0xfff << 10);
        let low = self.buf.read_u32(token + 4) & !(0xfff << 10);

        self.buf.patch_u32(token, high | ((size >> 12) << 10));
        self.buf.patch_u32(token + 4, low | ((size & 0xfff) << 10));
    }

    fn resolve(&mut self) -> Result<(), AsmError> {
        self.buf.resolve(0)
    }

    fn clear(&mut self) {
        self.buf.clear();
    }

    fn product(&self) -> Product<'_> {
        Product::Bytes {
            bytes: self.buf.bytes(),
            relocs: self.buf.relocs(),
        }
    }
}

impl Emit for Asm {
    fn mov_rr(&mut self, size: Size, dst: Gpr, src: Gpr) {
        if dst.0 == 31 || src.0 == 31 {
            // `add dst, src, #0`: the only form that reads or writes `sp`.
            self.dn(AddSubOp::Add.immediate(size), dst, src, 0);
        } else {
            // `orr dst, zr, src`.
            self.dnm(LogicOp::Orr.shifted(size), dst, Gpr::ZR, src);
        }
    }

    fn mov_imm(&mut self, size: Size, dst: Gpr, imm: u64) {
        debug_assert!(size == Size::X || imm >> 32 == 0, "{imm:#x} is not 32 bits");

        for piece in mov_sequence(size, imm) {
            self.word(
                piece.op.code(size).bits
                    | (u32::from(piece.shift / 16) << 21)
                    | (u32::from(piece.imm16) << 5)
                    | r(dst),
            );
        }
    }

    fn load(&mut self, width: Width, dst: Gpr, mem: &Mem) {
        debug_assert_ne!(width, Width::B16);
        self.mem_op(isa::load(width), r(dst), *mem);
    }

    fn load_signed(&mut self, width: Width, to: Size, dst: Gpr, mem: &Mem) {
        let Some(row) = isa::load_signed(width, to) else {
            debug_assert!(false, "no load of {width:?} sign-extends to {to:?}");
            return;
        };

        self.mem_op(row, r(dst), *mem);
    }

    fn store(&mut self, width: Width, src: Gpr, mem: &Mem) {
        debug_assert_ne!(width, Width::B16);
        self.mem_op(isa::store(width), r(src), *mem);
    }

    fn ldp(&mut self, size: Size, a: Gpr, b: Gpr, mem: &Mem) {
        let row = match size {
            Size::W => &isa::LDP_W,
            Size::X => &isa::LDP_X,
        };

        self.pair_op(row, a, b, *mem);
    }

    fn stp(&mut self, size: Size, a: Gpr, b: Gpr, mem: &Mem) {
        let row = match size {
            Size::W => &isa::STP_W,
            Size::X => &isa::STP_X,
        };

        self.pair_op(row, a, b, *mem);
    }

    fn fload(&mut self, width: Width, dst: Fpr, mem: &Mem) {
        self.mem_op(isa::load_float(width), v(dst), *mem);
    }

    fn fstore(&mut self, width: Width, src: Fpr, mem: &Mem) {
        self.mem_op(isa::store_float(width), v(src), *mem);
    }

    fn add_sub_rr(&mut self, op: AddSubOp, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        self.addsub_reg(op, size, dst, a, b, None);
    }

    fn add_sub_rr_lsl(&mut self, op: AddSubOp, size: Size, dst: Gpr, a: Gpr, b: Gpr, shift: u8) {
        self.addsub_reg(op, size, dst, a, b, Some(shift));
    }

    fn add_sub_ri(&mut self, op: AddSubOp, size: Size, dst: Gpr, a: Gpr, imm: u16, shifted: bool) {
        debug_assert!(imm < 4096, "{imm} is not 12 bits");
        let operand = (u32::from(shifted) << 22) | (u32::from(imm & 0xfff) << 10);

        self.dn(op.immediate(size), dst, a, operand);
    }

    fn logic_rr(&mut self, op: LogicOp, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        self.dnm(op.shifted(size), dst, a, b);
    }

    fn logic_ri(&mut self, op: BitmaskOp, size: Size, dst: Gpr, a: Gpr, imm: u64) {
        let Some((n, immr, imms)) = super::logical_imm(size, imm) else {
            debug_assert!(false, "{imm:#x} is not a bitmask immediate");
            return;
        };
        let operand = (u32::from(n) << 22) | (u32::from(immr) << 16) | (u32::from(imms) << 10);

        self.dn(op.immediate(size), dst, a, operand);
    }

    fn madd(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr, acc: Gpr) {
        self.dn(isa::MADD.of(size), dst, a, (r(b) << 16) | (r(acc) << 10));
    }

    fn msub(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr, acc: Gpr) {
        self.dn(isa::MSUB.of(size), dst, a, (r(b) << 16) | (r(acc) << 10));
    }

    fn sdiv(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        self.dnm(isa::SDIV.of(size), dst, a, b);
    }

    fn udiv(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        self.dnm(isa::UDIV.of(size), dst, a, b);
    }

    fn umulh(&mut self, dst: Gpr, a: Gpr, b: Gpr) {
        self.dnm(isa::UMULH, dst, a, b);
    }

    fn smulh(&mut self, dst: Gpr, a: Gpr, b: Gpr) {
        self.dnm(isa::SMULH, dst, a, b);
    }

    fn shift_rr(&mut self, op: ShiftOp, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        self.dnm(op.register(size), dst, a, b);
    }

    fn shift_ri(&mut self, op: ShiftOp, size: Size, dst: Gpr, a: Gpr, amount: u8) {
        let bits = size.bits();
        let amount = u32::from(amount);

        debug_assert!(amount < bits, "a shift by {amount} of {bits} bits");

        match op {
            ShiftOp::Lsl => self.ubfm(
                size,
                dst,
                a,
                (bits.wrapping_sub(amount) % bits) as u8,
                (bits - 1 - amount) as u8,
            ),
            ShiftOp::Lsr => self.ubfm(size, dst, a, amount as u8, (bits - 1) as u8),
            ShiftOp::Asr => self.sbfm(size, dst, a, amount as u8, (bits - 1) as u8),
            ShiftOp::Ror => self.extr(size, dst, a, a, amount as u8),
        }
    }

    fn ubfm(&mut self, size: Size, dst: Gpr, src: Gpr, immr: u8, imms: u8) {
        self.bitfield(isa::UBFM.of(size), size, dst, src, immr, imms);
    }

    fn sbfm(&mut self, size: Size, dst: Gpr, src: Gpr, immr: u8, imms: u8) {
        self.bitfield(isa::SBFM.of(size), size, dst, src, immr, imms);
    }

    fn extr(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr, lsb: u8) {
        debug_assert!(u32::from(lsb) < size.bits());
        self.dn(
            isa::EXTR.of(size),
            dst,
            a,
            (r(b) << 16) | (u32::from(lsb) << 10),
        );
    }

    fn clz(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.dn(BitOp::Clz.code(size), dst, src, 0);
    }

    fn rbit(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.dn(BitOp::Rbit.code(size), dst, src, 0);
    }

    fn rev(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.dn(BitOp::Rev.code(size), dst, src, 0);
    }

    fn rev16(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.dn(BitOp::Rev16.code(size), dst, src, 0);
    }

    fn csel(&mut self, size: Size, cond: Cond, dst: Gpr, a: Gpr, b: Gpr) {
        self.dn(
            isa::CSEL.of(size),
            dst,
            a,
            (r(b) << 16) | ((cond as u32) << 12),
        );
    }

    fn cset(&mut self, size: Size, cond: Cond, dst: Gpr) {
        debug_assert!(!matches!(cond, Cond::Al | Cond::Nv), "cset takes no always");
        // `csinc dst, zr, zr, !cond`.
        let operand = (r(Gpr::ZR) << 16) | ((cond.negate() as u32) << 12);

        self.dn(isa::CSINC.of(size), dst, Gpr::ZR, operand);
    }

    fn b(&mut self, to: Label) {
        self.branch(0x1400_0000, to, FixupKind::Imm26);
    }

    fn adr(&mut self, dst: Gpr, to: Label) {
        self.branch(isa::ADR.bits | r(dst), to, FixupKind::Adr21);
    }

    fn b_cond(&mut self, cond: Cond, to: Label) {
        self.branch(0x5400_0000 | cond as u32, to, FixupKind::Imm19);
    }

    fn cbz(&mut self, size: Size, rt: Gpr, to: Label) {
        self.branch(sf(size) | 0x3400_0000 | r(rt), to, FixupKind::Imm19);
    }

    fn cbnz(&mut self, size: Size, rt: Gpr, to: Label) {
        self.branch(sf(size) | 0x3500_0000 | r(rt), to, FixupKind::Imm19);
    }

    fn tbz(&mut self, rt: Gpr, bit: u8, to: Label) {
        debug_assert!(bit < 64);
        let b5 = u32::from(bit >> 5 & 1) << 31;

        self.branch(
            b5 | 0x3600_0000 | (u32::from(bit & 31) << 19) | r(rt),
            to,
            FixupKind::Imm14,
        );
    }

    fn tbnz(&mut self, rt: Gpr, bit: u8, to: Label) {
        debug_assert!(bit < 64);
        let b5 = u32::from(bit >> 5 & 1) << 31;

        self.branch(
            b5 | 0x3700_0000 | (u32::from(bit & 31) << 19) | r(rt),
            to,
            FixupKind::Imm14,
        );
    }

    fn br(&mut self, rn: Gpr) {
        self.word(0xd61f_0000 | (r(rn) << 5));
    }

    fn blr(&mut self, rn: Gpr) {
        self.word(0xd63f_0000 | (r(rn) << 5));
    }

    fn bl_sym(&mut self, sym: SymId) {
        let at = self.buf.pos();

        self.word(0x9400_0000);
        self.buf.reloc(at, RelocKind::A64Call26, sym, 0);
    }

    fn ret(&mut self) {
        self.word(0xd65f_03c0);
    }

    fn adrp_add_sym(&mut self, dst: Gpr, sym: SymId, addend: i32) {
        debug_assert!(dst.0 < 31, "the address is built in a general register");
        let at = self.buf.pos();

        self.word(isa::ADRP.bits | r(dst));
        self.buf
            .reloc(at, RelocKind::A64Page21, sym, i64::from(addend));
        self.dn(AddSubOp::Add.immediate(Size::X), dst, dst, 0);
        self.buf.reloc(
            at + 4,
            RelocKind::A64PageOff12 {
                scale: 1,
            },
            sym,
            i64::from(addend),
        );
    }

    fn adrp_ldr_got(&mut self, dst: Gpr, sym: SymId) {
        debug_assert!(dst.0 < 31, "the address is built in a general register");
        let at = self.buf.pos();

        self.word(isa::ADRP.bits | r(dst));
        self.buf.reloc(at, RelocKind::A64GotPage21, sym, 0);
        self.dn(isa::LDR_X.scaled, dst, dst, 0);
        self.buf.reloc(at + 4, RelocKind::A64GotPageOff12, sym, 0);
    }

    fn sub_sp_patchable(&mut self) -> u32 {
        let at = self.buf.pos();

        // `sub sp, sp, #0, lsl #12` then `sub sp, sp, #0`.
        let sub = AddSubOp::Sub.immediate(Size::X);

        self.dn(sub, Gpr::SP, Gpr::SP, 1 << 22);
        self.dn(sub, Gpr::SP, Gpr::SP, 0);
        at
    }

    fn fmov_rr(&mut self, p: Prec, dst: Fpr, src: Fpr) {
        self.fp2(0x1e20_4000, p, dst, src);
    }

    fn fmov_to_gpr(&mut self, p: Prec, dst: Gpr, src: Fpr) {
        let base = match p {
            Prec::F32 => 0x1e26_0000,
            Prec::F64 => 0x9e66_0000,
        };

        self.word(base | (v(src) << 5) | r(dst));
    }

    fn fmov_from_gpr(&mut self, p: Prec, dst: Fpr, src: Gpr) {
        let base = match p {
            Prec::F32 => 0x1e27_0000,
            Prec::F64 => 0x9e67_0000,
        };

        self.word(base | (r(src) << 5) | v(dst));
    }

    fn farith(&mut self, op: FArith, p: Prec, dst: Fpr, a: Fpr, b: Fpr) {
        let op = match op {
            FArith::Mul => 0,
            FArith::Div => 1,
            FArith::Add => 2,
            FArith::Sub => 3,
            FArith::Max => 4,
            FArith::Min => 5,
        };

        self.word(0x1e20_0800 | ftype(p) | (v(b) << 16) | (op << 12) | (v(a) << 5) | v(dst));
    }

    fn fsqrt(&mut self, p: Prec, dst: Fpr, src: Fpr) {
        self.fp2(0x1e21_c000, p, dst, src);
    }

    fn fneg(&mut self, p: Prec, dst: Fpr, src: Fpr) {
        self.fp2(0x1e21_4000, p, dst, src);
    }

    fn fabs(&mut self, p: Prec, dst: Fpr, src: Fpr) {
        self.fp2(0x1e20_c000, p, dst, src);
    }

    fn frint(&mut self, mode: Rint, p: Prec, dst: Fpr, src: Fpr) {
        let base = match mode {
            Rint::N => 0x1e24_4000,
            Rint::P => 0x1e24_c000,
            Rint::M => 0x1e25_4000,
            Rint::Z => 0x1e25_c000,
            Rint::A => 0x1e26_4000,
            Rint::X => 0x1e27_4000,
            Rint::I => 0x1e27_c000,
        };

        self.fp2(base, p, dst, src);
    }

    fn fcmp(&mut self, p: Prec, a: Fpr, b: Fpr) {
        self.word(0x1e20_2000 | ftype(p) | (v(b) << 16) | (v(a) << 5));
    }

    fn fmadd(&mut self, p: Prec, dst: Fpr, a: Fpr, b: Fpr, c: Fpr) {
        self.word(0x1f00_0000 | ftype(p) | (v(b) << 16) | (v(c) << 10) | (v(a) << 5) | v(dst));
    }

    fn fcsel(&mut self, p: Prec, cond: Cond, dst: Fpr, a: Fpr, b: Fpr) {
        self.word(
            0x1e20_0c00 | ftype(p) | (v(b) << 16) | ((cond as u32) << 12) | (v(a) << 5) | v(dst),
        );
    }

    fn fcvt(&mut self, from: Prec, dst: Fpr, src: Fpr) {
        let base = match from {
            Prec::F32 => 0x1e22_c000,
            Prec::F64 => 0x1e62_4000,
        };

        self.word(base | (v(src) << 5) | v(dst));
    }

    fn scvtf(&mut self, size: Size, p: Prec, dst: Fpr, src: Gpr) {
        self.word(sf(size) | 0x1e22_0000 | ftype(p) | (r(src) << 5) | v(dst));
    }

    fn ucvtf(&mut self, size: Size, p: Prec, dst: Fpr, src: Gpr) {
        self.word(sf(size) | 0x1e23_0000 | ftype(p) | (r(src) << 5) | v(dst));
    }

    fn fcvtzs(&mut self, p: Prec, size: Size, dst: Gpr, src: Fpr) {
        self.word(sf(size) | 0x1e38_0000 | ftype(p) | (v(src) << 5) | r(dst));
    }

    fn fcvtzu(&mut self, p: Prec, size: Size, dst: Gpr, src: Fpr) {
        self.word(sf(size) | 0x1e39_0000 | ftype(p) | (v(src) << 5) | r(dst));
    }

    fn ldxr(&mut self, width: Width, dst: Gpr, base: Gpr) {
        self.exclusive(0x085f_7c00, width, 0, dst, base);
    }

    fn stxr(&mut self, width: Width, status: Gpr, src: Gpr, base: Gpr) {
        self.exclusive(0x0800_7c00, width, r(status), src, base);
    }

    fn ldaxr(&mut self, width: Width, dst: Gpr, base: Gpr) {
        self.exclusive(0x085f_fc00, width, 0, dst, base);
    }

    fn stlxr(&mut self, width: Width, status: Gpr, src: Gpr, base: Gpr) {
        self.exclusive(0x0800_fc00, width, r(status), src, base);
    }

    fn ldar(&mut self, width: Width, dst: Gpr, base: Gpr) {
        self.exclusive(0x08df_fc00, width, 0, dst, base);
    }

    fn stlr(&mut self, width: Width, src: Gpr, base: Gpr) {
        self.exclusive(0x089f_fc00, width, 0, src, base);
    }

    fn dmb(&mut self, kind: Barrier) {
        self.word(match kind {
            Barrier::Ish => 0xd503_3bbf,
            Barrier::IshLd => 0xd503_39bf,
            Barrier::IshSt => 0xd503_3abf,
        });
    }

    fn yield_(&mut self) {
        self.word(0xd503_203f);
    }

    fn isb(&mut self) {
        self.word(0xd503_3fdf);
    }

    fn mrs_cntvct(&mut self, dst: Gpr) {
        self.word(0xd53b_e040 | r(dst));
    }

    fn verbatim(&mut self, words: &[u32]) {
        for &word in words {
            self.word(word);
        }
    }

    fn brk(&mut self, imm: u16) {
        self.word(0xd420_0000 | (u32::from(imm) << 5));
    }

    fn nop(&mut self) {
        self.word(0xd503_201f);
    }

    fn cnt_8b(&mut self, dst: Fpr, src: Fpr) {
        self.word(0x0e20_5800 | (v(src) << 5) | v(dst));
    }

    fn addv_8b(&mut self, dst: Fpr, src: Fpr) {
        self.word(0x0e31_b800 | (v(src) << 5) | v(dst));
    }

    fn neon(&mut self, op: Neon, lane: u8, dst: Fpr, a: Fpr, b: Fpr) {
        self.word(op.word(lane) | (v(b) << 16) | (v(a) << 5) | v(dst));
    }

    fn neon_not(&mut self, dst: Fpr, src: Fpr) {
        self.word(0x6e20_5800 | (v(src) << 5) | v(dst));
    }

    fn neon_dup(&mut self, lane: u8, dst: Fpr, src: Gpr) {
        self.word(0x4e00_0c00 | (u32::from(lane) << 16) | (r(src) << 5) | v(dst));
    }

    fn neon_dup_lane(&mut self, lane: u8, dst: Fpr, src: Fpr) {
        self.word(0x4e00_0400 | (u32::from(lane) << 16) | (v(src) << 5) | v(dst));
    }

    fn neon_umov_d(&mut self, dst: Gpr, src: Fpr, index: u8) {
        self.word(0x4e08_3c00 | (u32::from(index) << 20) | (v(src) << 5) | r(dst));
    }

    fn neon_ins_d(&mut self, dst: Fpr, index: u8, src: Gpr) {
        self.word(0x4e08_1c00 | (u32::from(index) << 20) | (r(src) << 5) | v(dst));
    }

    fn neon_tbl(&mut self, dst: Fpr, table: Fpr, indices: Fpr) {
        self.word(0x4e00_0000 | (v(indices) << 16) | (v(table) << 5) | v(dst));
    }

    fn neon_sign_bytes(&mut self, dst: Fpr, src: Fpr) {
        self.word(0x4f09_0400 | (v(src) << 5) | v(dst));
    }
}

impl Asm {
    fn bitfield(&mut self, code: Encoding, size: Size, dst: Gpr, src: Gpr, immr: u8, imms: u8) {
        let limit = size.bits();

        debug_assert!(
            u32::from(immr) < limit && u32::from(imms) < limit,
            "bitfield {immr}, {imms}"
        );
        self.dn(
            code,
            dst,
            src,
            (u32::from(immr) << 16) | (u32::from(imms) << 10),
        );
    }
}
