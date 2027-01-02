//! The binary encoder (part A2): `impl Emit for Asm`, written from the Arm Architecture Reference
//! Manual and checked against `llvm-mc` fixtures (`tests/a64_fixtures.rs`). Integer data
//! processing, loads, stores and addresses take their bits from the generated encodings, through the rows of `jaic_isa::a64`.
//!
//! Where the trait leaves a choice, the encoder does what an assembler does with the same operands
//! (the fixtures compare them): register 31 is `sp` or `xzr` as the method says, a load offset takes
//! the scaled form when it can and the unscaled one otherwise, and `add`/`sub` with `sp` as an
//! operand use the extended-register form.
use jaic_isa::a64::{self as isa, Access, BitOp, Code as Encoding, Pair};
use jaic_object::{RelocKind, SymId};

use super::{
    AddSubOp, Barrier, BitmaskOp, Cond, Emit, Extend, FArith, FloatUnary, Fpr, Gpr, LogicOp, Mem,
    Neon, ShiftOp, Size, Width, mov_sequence,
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

    /// `add`/`sub` of two registers. With no `shift`, register 31 as an operand that can be `sp`
    /// is `sp`, which takes the extended-register form; with one, it is the zero register.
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

    /// A base word with `d` in `Rd`, `n` in `Rn` and the other fields in `rest`, for register
    /// fields that may name vector registers.
    fn rdn(&mut self, base: u32, d: u32, n: u32, rest: u32) {
        self.word(base | rest | (n << 5) | d);
    }

    /// As [`Self::rdn`], of a generated encoding.
    fn float_dn(&mut self, code: Encoding, d: u32, n: u32, rest: u32) {
        self.rdn(code.bits, d, n, rest);
    }

    /// A conditional-branch style instruction with a label in bits 5 and up.
    fn branch(&mut self, word: u32, to: Label, kind: FixupKind) {
        let at = self.buf.pos();

        self.word(word);
        self.buf.fixup(at, to, kind);
    }

    /// `ldxr` and its relatives, whose size field is clear in `code`.
    fn exclusive(&mut self, code: Encoding, width: Width, rs: u32, rt: Gpr, rn: Gpr) {
        debug_assert_ne!(width, Width::B16);
        self.word(
            code.bits | (width.bytes().trailing_zeros() << 30) | (rs << 16) | (r(rn) << 5) | r(rt),
        );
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
        Product {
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
        self.branch(isa::B, to, FixupKind::Imm26);
    }

    fn adr(&mut self, dst: Gpr, to: Label) {
        self.branch(isa::ADR.bits | r(dst), to, FixupKind::Adr21);
    }

    fn b_cond(&mut self, cond: Cond, to: Label) {
        self.branch(isa::B_COND | cond as u32, to, FixupKind::Imm19);
    }

    fn cbz(&mut self, size: Size, rt: Gpr, to: Label) {
        self.branch(sf(size) | isa::CBZ | r(rt), to, FixupKind::Imm19);
    }

    fn cbnz(&mut self, size: Size, rt: Gpr, to: Label) {
        self.branch(sf(size) | isa::CBNZ | r(rt), to, FixupKind::Imm19);
    }

    fn tbz(&mut self, rt: Gpr, bit: u8, to: Label) {
        debug_assert!(bit < 64);
        let b5 = u32::from(bit >> 5 & 1) << 31;

        self.branch(
            b5 | isa::TBZ | (u32::from(bit & 31) << 19) | r(rt),
            to,
            FixupKind::Imm14,
        );
    }

    fn tbnz(&mut self, rt: Gpr, bit: u8, to: Label) {
        debug_assert!(bit < 64);
        let b5 = u32::from(bit >> 5 & 1) << 31;

        self.branch(
            b5 | isa::TBNZ | (u32::from(bit & 31) << 19) | r(rt),
            to,
            FixupKind::Imm14,
        );
    }

    fn br(&mut self, rn: Gpr) {
        self.word(isa::BR | (r(rn) << 5));
    }

    fn blr(&mut self, rn: Gpr) {
        self.word(isa::BLR | (r(rn) << 5));
    }

    fn bl_sym(&mut self, sym: SymId) {
        let at = self.buf.pos();

        self.word(isa::BL);
        self.buf.reloc(at, RelocKind::A64Call26, sym, 0);
    }

    fn bl(&mut self, to: Label) {
        self.branch(0x9400_0000, to, FixupKind::Imm26);
    }

    fn b_sym(&mut self, sym: SymId) {
        let at = self.buf.pos();

        self.word(0x1400_0000);
        // Linkers treat a 26-bit branch alike with and without the link.
        self.buf.reloc(at, RelocKind::A64Call26, sym, 0);
    }

    fn ret(&mut self) {
        self.word(isa::RET);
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
        self.float_dn(isa::FMOV.of(p), v(dst), v(src), 0);
    }

    fn fmov_to_gpr(&mut self, p: Prec, dst: Gpr, src: Fpr) {
        self.float_dn(isa::FMOV_TO_GPR.of(p), r(dst), v(src), 0);
    }

    fn fmov_from_gpr(&mut self, p: Prec, dst: Fpr, src: Gpr) {
        self.float_dn(isa::FMOV_FROM_GPR.of(p), v(dst), r(src), 0);
    }

    fn farith(&mut self, op: FArith, p: Prec, dst: Fpr, a: Fpr, b: Fpr) {
        self.float_dn(op.code(p), v(dst), v(a), v(b) << 16);
    }

    fn funary(&mut self, op: FloatUnary, p: Prec, dst: Fpr, src: Fpr) {
        self.float_dn(op.code(p), v(dst), v(src), 0);
    }

    fn fcmp(&mut self, p: Prec, a: Fpr, b: Fpr) {
        self.float_dn(isa::FCMP.of(p), 0, v(a), v(b) << 16);
    }

    fn fmadd(&mut self, p: Prec, dst: Fpr, a: Fpr, b: Fpr, c: Fpr) {
        let rest = (v(b) << 16) | (v(c) << 10);

        self.float_dn(isa::FMADD.of(p), v(dst), v(a), rest);
    }

    fn fcsel(&mut self, p: Prec, cond: Cond, dst: Fpr, a: Fpr, b: Fpr) {
        let rest = (v(b) << 16) | ((cond as u32) << 12);

        self.float_dn(isa::FCSEL.of(p), v(dst), v(a), rest);
    }

    fn fcvt(&mut self, from: Prec, dst: Fpr, src: Fpr) {
        self.float_dn(isa::fcvt(from), v(dst), v(src), 0);
    }

    fn scvtf(&mut self, size: Size, p: Prec, dst: Fpr, src: Gpr) {
        self.float_dn(isa::int_to_float(true, size, p), v(dst), r(src), 0);
    }

    fn ucvtf(&mut self, size: Size, p: Prec, dst: Fpr, src: Gpr) {
        self.float_dn(isa::int_to_float(false, size, p), v(dst), r(src), 0);
    }

    fn fcvtzs(&mut self, p: Prec, size: Size, dst: Gpr, src: Fpr) {
        self.float_dn(isa::float_to_int(true, p, size), r(dst), v(src), 0);
    }

    fn fcvtzu(&mut self, p: Prec, size: Size, dst: Gpr, src: Fpr) {
        self.float_dn(isa::float_to_int(false, p, size), r(dst), v(src), 0);
    }

    fn ldxr(&mut self, width: Width, dst: Gpr, base: Gpr) {
        self.exclusive(isa::LDXR, width, 0, dst, base);
    }

    fn stxr(&mut self, width: Width, status: Gpr, src: Gpr, base: Gpr) {
        self.exclusive(isa::STXR, width, r(status), src, base);
    }

    fn ldaxr(&mut self, width: Width, dst: Gpr, base: Gpr) {
        self.exclusive(isa::LDAXR, width, 0, dst, base);
    }

    fn stlxr(&mut self, width: Width, status: Gpr, src: Gpr, base: Gpr) {
        self.exclusive(isa::STLXR, width, r(status), src, base);
    }

    fn ldar(&mut self, width: Width, dst: Gpr, base: Gpr) {
        self.exclusive(isa::LDAR, width, 0, dst, base);
    }

    fn stlr(&mut self, width: Width, src: Gpr, base: Gpr) {
        self.exclusive(isa::STLR, width, 0, src, base);
    }

    fn dmb(&mut self, kind: Barrier) {
        self.word(kind.word());
    }

    fn yield_(&mut self) {
        self.word(isa::YIELD);
    }

    fn isb(&mut self) {
        self.word(isa::ISB);
    }

    fn mrs_cntvct(&mut self, dst: Gpr) {
        self.word(isa::MRS_CNTVCT | r(dst));
    }

    fn verbatim(&mut self, words: &[u32]) {
        for &word in words {
            self.word(word);
        }
    }

    fn brk(&mut self, imm: u16) {
        self.word(isa::BRK | (u32::from(imm) << 5));
    }

    fn nop(&mut self) {
        self.word(isa::NOP);
    }

    fn cnt_8b(&mut self, dst: Fpr, src: Fpr) {
        self.rdn(isa::CNT_8B, v(dst), v(src), 0);
    }

    fn addv_8b(&mut self, dst: Fpr, src: Fpr) {
        self.rdn(isa::ADDV_8B, v(dst), v(src), 0);
    }

    fn neon(&mut self, op: Neon, lane: u8, dst: Fpr, a: Fpr, b: Fpr) {
        self.rdn(op.word(lane), v(dst), v(a), v(b) << 16);
    }

    fn neon_not(&mut self, dst: Fpr, src: Fpr) {
        self.rdn(isa::NOT, v(dst), v(src), 0);
    }

    fn neon_dup(&mut self, lane: u8, dst: Fpr, src: Gpr) {
        self.rdn(isa::dup_from_gpr(lane), v(dst), r(src), 0);
    }

    fn neon_dup_lane(&mut self, lane: u8, dst: Fpr, src: Fpr) {
        self.rdn(isa::dup_lane(lane), v(dst), v(src), 0);
    }

    fn neon_umov_d(&mut self, dst: Gpr, src: Fpr, index: u8) {
        self.rdn(isa::umov_d(index), r(dst), v(src), 0);
    }

    fn neon_ins_d(&mut self, dst: Fpr, index: u8, src: Gpr) {
        self.rdn(isa::ins_d(index), v(dst), r(src), 0);
    }

    fn neon_tbl(&mut self, dst: Fpr, table: Fpr, indices: Fpr) {
        self.rdn(isa::TBL, v(dst), v(table), v(indices) << 16);
    }

    fn neon_sign_bytes(&mut self, dst: Fpr, src: Fpr) {
        self.rdn(isa::SIGN_BYTES, v(dst), v(src), 0);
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
