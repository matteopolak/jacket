//! The binary encoder (part A2): `impl Emit for Asm`, written from the Arm Architecture Reference
//! Manual and checked against `llvm-mc` fixtures (`tests/a64_fixtures.rs`).
//!
//! Where the trait leaves a choice, the encoder follows what [`Text`](super::Text) prints, so the
//! two emitters mean the same instruction: register 31 is `sp` or `xzr` exactly as `Text` names
//! it, a load offset takes the scaled form when it can and the unscaled one otherwise, and
//! `add`/`sub` with `sp` as an operand use the extended-register form the assembler picks.
use jaic_object::{RelocKind, SymId};

use super::{
    AddSub, Barrier, Cond, Emit, Extend, FArith, Fpr, Gpr, Logic, Mem, MovOp, Neon, Rint, ShiftOp,
    Size, Width, mov_sequence,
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

/// log2 of the bytes of an access.
fn log2(width: Width) -> u32 {
    width.bytes().trailing_zeros()
}

impl Asm {
    fn word(&mut self, w: u32) {
        self.buf.put_u32(w);
    }

    /// A load or store of one register (`size` is the `size` field, `scale` the log2 of the bytes
    /// moved, `opc` the opcode field, `vec` selects the float and vector registers).
    fn mem_op(&mut self, size: u32, scale: u32, opc: u32, vec: bool, rt: u32, mem: Mem) {
        let head = (size << 30) | (opc << 22) | (u32::from(vec) << 26) | rt;

        match mem {
            Mem::Offset {
                base,
                disp,
            } => {
                let n = r(base) << 5;
                let mask = (1i32 << scale) - 1;

                if disp >= 0 && disp & mask == 0 && (disp >> scale) < 4096 {
                    self.word(0x3900_0000 | head | (((disp >> scale) as u32) << 10) | n);
                } else {
                    debug_assert!((-256..256).contains(&disp), "offset {disp} has no form");
                    self.word(0x3800_0000 | head | (((disp as u32) & 0x1ff) << 12) | n);
                }
            }
            Mem::Pre {
                base,
                disp,
            } => {
                debug_assert!((-256..256).contains(&disp), "offset {disp} has no form");
                self.word(0x3800_0c00 | head | (((disp as u32) & 0x1ff) << 12) | (r(base) << 5));
            }
            Mem::Post {
                base,
                disp,
            } => {
                debug_assert!((-256..256).contains(&disp), "offset {disp} has no form");
                self.word(0x3800_0400 | head | (((disp as u32) & 0x1ff) << 12) | (r(base) << 5));
            }
            Mem::Indexed {
                base,
                index,
                extend,
                scaled,
            } => {
                let option = match extend {
                    Extend::Uxtw => 0b010,
                    Extend::Lsl => 0b011,
                    Extend::Sxtw => 0b110,
                    Extend::Sxtx => 0b111,
                };
                // A byte access spells its shift `#0` and that sets S.
                let s = u32::from(scaled || (size == 0 && scale == 0));

                self.word(
                    0x3820_0800
                        | head
                        | (r(index) << 16)
                        | (option << 13)
                        | (s << 12)
                        | (r(base) << 5),
                );
            }
        }
    }

    /// `ldp` or `stp`.
    fn pair(&mut self, load: bool, size: Size, a: Gpr, b: Gpr, mem: Mem) {
        let (opc, scale) = match size {
            Size::X => (2u32, 3),
            Size::W => (0, 2),
        };
        let (mode, base, disp) = match mem {
            Mem::Offset {
                base,
                disp,
            } => (2u32, base, disp),
            Mem::Pre {
                base,
                disp,
            } => (3, base, disp),
            Mem::Post {
                base,
                disp,
            } => (1, base, disp),
            Mem::Indexed {
                ..
            } => {
                debug_assert!(false, "a register pair has no indexed form");
                return;
            }
        };

        debug_assert!(
            disp & ((1 << scale) - 1) == 0 && (-64..64).contains(&(disp >> scale)),
            "pair offset {disp} has no form"
        );
        self.word(
            (opc << 30)
                | 0x2800_0000
                | (mode << 23)
                | (u32::from(load) << 22)
                | ((((disp >> scale) as u32) & 0x7f) << 15)
                | (r(b) << 10)
                | (r(base) << 5)
                | r(a),
        );
    }

    /// `add`/`sub` of two registers. With no `shift`, register 31 is `sp` as an operand `Text` names
    /// `sp`, which takes the extended-register form; with one, it is the zero register.
    #[allow(
        clippy::too_many_arguments,
        reason = "one operand per field of the instruction"
    )]
    fn addsub_reg(
        &mut self,
        op: AddSub,
        flags: bool,
        size: Size,
        d: Gpr,
        a: Gpr,
        b: Gpr,
        shift: Option<u8>,
    ) {
        let head = sf(size) | (u32::from(op == AddSub::Sub) << 30) | (u32::from(flags) << 29);

        match shift {
            None if a.0 == 31 || (d.0 == 31 && !flags) => {
                let option = if size == Size::X {
                    0b011
                } else {
                    0b010
                };

                self.word(head | 0x0b20_0000 | (r(b) << 16) | (option << 13) | (r(a) << 5) | r(d));
            }
            _ => {
                let sh = u32::from(shift.unwrap_or(0));

                debug_assert!(
                    sh < if size == Size::X {
                        64
                    } else {
                        32
                    }
                );
                self.word(head | 0x0b00_0000 | (r(b) << 16) | (sh << 10) | (r(a) << 5) | r(d));
            }
        }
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
        self.word(base | (log2(width) << 30) | (rs << 16) | (r(rn) << 5) | r(rt));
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
            self.word(sf(size) | 0x1100_0000 | (r(src) << 5) | r(dst));
        } else {
            self.word(sf(size) | 0x2a00_03e0 | (r(src) << 16) | r(dst));
        }
    }

    fn mov_imm(&mut self, size: Size, dst: Gpr, imm: u64) {
        debug_assert!(size == Size::X || imm >> 32 == 0, "{imm:#x} is not 32 bits");

        for piece in mov_sequence(size, imm) {
            let op = match piece.op {
                MovOp::N => 0x1280_0000,
                MovOp::Z => 0x5280_0000,
                MovOp::K => 0x7280_0000,
            };

            self.word(
                sf(size)
                    | op
                    | (u32::from(piece.shift / 16) << 21)
                    | (u32::from(piece.imm16) << 5)
                    | r(dst),
            );
        }
    }

    fn load(&mut self, width: Width, dst: Gpr, mem: &Mem) {
        debug_assert_ne!(width, Width::B16);
        self.mem_op(log2(width), log2(width), 1, false, r(dst), *mem);
    }

    fn load_signed(&mut self, width: Width, to: Size, dst: Gpr, mem: &Mem) {
        debug_assert!(width != Width::B8 && width != Width::B16);
        debug_assert!(
            width != Width::B4 || to == Size::X,
            "ldrsw has only an x form"
        );
        let opc = if to == Size::X {
            2
        } else {
            3
        };

        self.mem_op(log2(width), log2(width), opc, false, r(dst), *mem);
    }

    fn store(&mut self, width: Width, src: Gpr, mem: &Mem) {
        debug_assert_ne!(width, Width::B16);
        self.mem_op(log2(width), log2(width), 0, false, r(src), *mem);
    }

    fn ldp(&mut self, size: Size, a: Gpr, b: Gpr, mem: &Mem) {
        self.pair(true, size, a, b, *mem);
    }

    fn stp(&mut self, size: Size, a: Gpr, b: Gpr, mem: &Mem) {
        self.pair(false, size, a, b, *mem);
    }

    fn fload(&mut self, width: Width, dst: Fpr, mem: &Mem) {
        let (size, opc) = fsize(width, true);

        self.mem_op(size, log2(width), opc, true, v(dst), *mem);
    }

    fn fstore(&mut self, width: Width, src: Fpr, mem: &Mem) {
        let (size, opc) = fsize(width, false);

        self.mem_op(size, log2(width), opc, true, v(src), *mem);
    }

    fn add_sub_rr(&mut self, op: AddSub, flags: bool, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        self.addsub_reg(op, flags, size, dst, a, b, None);
    }

    fn add_sub_rr_lsl(
        &mut self,
        op: AddSub,
        flags: bool,
        size: Size,
        dst: Gpr,
        a: Gpr,
        b: Gpr,
        shift: u8,
    ) {
        self.addsub_reg(op, flags, size, dst, a, b, Some(shift));
    }

    fn add_sub_ri(
        &mut self,
        op: AddSub,
        flags: bool,
        size: Size,
        dst: Gpr,
        a: Gpr,
        imm: u16,
        shifted: bool,
    ) {
        debug_assert!(imm < 4096, "{imm} is not 12 bits");
        self.word(
            sf(size)
                | (u32::from(op == AddSub::Sub) << 30)
                | (u32::from(flags) << 29)
                | 0x1100_0000
                | (u32::from(shifted) << 22)
                | (u32::from(imm & 0xfff) << 10)
                | (r(a) << 5)
                | r(dst),
        );
    }

    fn logic_rr(&mut self, op: Logic, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        let (opc, n) = match op {
            Logic::And => (0, 0),
            Logic::Orr => (1, 0),
            Logic::Eor => (2, 0),
            Logic::Ands => (3, 0),
            Logic::Bic => (0, 1),
            Logic::Orn => (1, 1),
            Logic::Eon => (2, 1),
            Logic::Bics => (3, 1),
        };

        self.word(
            sf(size) | (opc << 29) | 0x0a00_0000 | (n << 21) | (r(b) << 16) | (r(a) << 5) | r(dst),
        );
    }

    fn logic_ri(&mut self, op: Logic, size: Size, dst: Gpr, a: Gpr, imm: u64) {
        let opc = match op {
            Logic::And => 0,
            Logic::Orr => 1,
            Logic::Eor => 2,
            Logic::Ands => 3,
            _ => {
                debug_assert!(false, "{op:?} has no immediate form");
                return;
            }
        };
        let Some((n, immr, imms)) = super::logical_imm(size, imm) else {
            debug_assert!(false, "{imm:#x} is not a bitmask immediate");
            return;
        };

        self.word(
            sf(size)
                | (opc << 29)
                | 0x1200_0000
                | (u32::from(n) << 22)
                | (u32::from(immr) << 16)
                | (u32::from(imms) << 10)
                | (r(a) << 5)
                | r(dst),
        );
    }

    fn madd(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr, acc: Gpr) {
        self.word(sf(size) | 0x1b00_0000 | (r(b) << 16) | (r(acc) << 10) | (r(a) << 5) | r(dst));
    }

    fn msub(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr, acc: Gpr) {
        self.word(sf(size) | 0x1b00_8000 | (r(b) << 16) | (r(acc) << 10) | (r(a) << 5) | r(dst));
    }

    fn sdiv(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        self.word(sf(size) | 0x1ac0_0c00 | (r(b) << 16) | (r(a) << 5) | r(dst));
    }

    fn udiv(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        self.word(sf(size) | 0x1ac0_0800 | (r(b) << 16) | (r(a) << 5) | r(dst));
    }

    fn umulh(&mut self, dst: Gpr, a: Gpr, b: Gpr) {
        self.word(0x9bc0_7c00 | (r(b) << 16) | (r(a) << 5) | r(dst));
    }

    fn smulh(&mut self, dst: Gpr, a: Gpr, b: Gpr) {
        self.word(0x9b40_7c00 | (r(b) << 16) | (r(a) << 5) | r(dst));
    }

    fn shift_rr(&mut self, op: ShiftOp, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        let base = match op {
            ShiftOp::Lsl => 0x1ac0_2000,
            ShiftOp::Lsr => 0x1ac0_2400,
            ShiftOp::Asr => 0x1ac0_2800,
            ShiftOp::Ror => 0x1ac0_2c00,
        };

        self.word(sf(size) | base | (r(b) << 16) | (r(a) << 5) | r(dst));
    }

    fn shift_ri(&mut self, op: ShiftOp, size: Size, dst: Gpr, a: Gpr, amount: u8) {
        let bits = if size == Size::X {
            64
        } else {
            32
        };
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
        self.bitfield(0x5300_0000, size, dst, src, immr, imms);
    }

    fn sbfm(&mut self, size: Size, dst: Gpr, src: Gpr, immr: u8, imms: u8) {
        self.bitfield(0x1300_0000, size, dst, src, immr, imms);
    }

    fn extr(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr, lsb: u8) {
        debug_assert!(
            u32::from(lsb)
                < if size == Size::X {
                    64
                } else {
                    32
                }
        );
        let n = if size == Size::X {
            1 << 22
        } else {
            0
        };

        self.word(
            sf(size)
                | 0x1380_0000
                | n
                | (r(b) << 16)
                | (u32::from(lsb) << 10)
                | (r(a) << 5)
                | r(dst),
        );
    }

    fn clz(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.word(sf(size) | 0x5ac0_1000 | (r(src) << 5) | r(dst));
    }

    fn rbit(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.word(sf(size) | 0x5ac0_0000 | (r(src) << 5) | r(dst));
    }

    fn rev(&mut self, size: Size, dst: Gpr, src: Gpr) {
        // `rev` is opcode 3 on x registers and 2 on w registers.
        let op = if size == Size::X {
            0x0c00
        } else {
            0x0800
        };

        self.word(sf(size) | 0x5ac0_0000 | op | (r(src) << 5) | r(dst));
    }

    fn rev16(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.word(sf(size) | 0x5ac0_0400 | (r(src) << 5) | r(dst));
    }

    fn csel(&mut self, size: Size, cond: Cond, dst: Gpr, a: Gpr, b: Gpr) {
        self.word(
            sf(size) | 0x1a80_0000 | (r(b) << 16) | ((cond as u32) << 12) | (r(a) << 5) | r(dst),
        );
    }

    fn cset(&mut self, size: Size, cond: Cond, dst: Gpr) {
        debug_assert!(!matches!(cond, Cond::Al | Cond::Nv), "cset takes no always");
        // `csinc dst, zr, zr, !cond`.
        self.word(sf(size) | 0x1a9f_07e0 | (((cond as u32) ^ 1) << 12) | r(dst));
    }

    fn b(&mut self, to: Label) {
        self.branch(0x1400_0000, to, FixupKind::Imm26);
    }

    fn adr(&mut self, dst: Gpr, to: Label) {
        self.branch(0x1000_0000 | r(dst), to, FixupKind::Adr21);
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

        self.word(0x9000_0000 | r(dst));
        self.buf
            .reloc(at, RelocKind::A64Page21, sym, i64::from(addend));
        self.word(0x9100_0000 | (r(dst) << 5) | r(dst));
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

        self.word(0x9000_0000 | r(dst));
        self.buf.reloc(at, RelocKind::A64GotPage21, sym, 0);
        self.word(0xf940_0000 | (r(dst) << 5) | r(dst));
        self.buf.reloc(at + 4, RelocKind::A64GotPageOff12, sym, 0);
    }

    fn sub_sp_patchable(&mut self) -> u32 {
        let at = self.buf.pos();

        self.word(0xd140_03ff);
        self.word(0xd100_03ff);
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
    fn bitfield(&mut self, base: u32, size: Size, dst: Gpr, src: Gpr, immr: u8, imms: u8) {
        let limit = if size == Size::X {
            64
        } else {
            32
        };

        debug_assert!(immr < limit && imms < limit, "bitfield {immr}, {imms}");
        let n = if size == Size::X {
            1 << 22
        } else {
            0
        };

        self.word(
            sf(size)
                | base
                | n
                | (u32::from(immr) << 16)
                | (u32::from(imms) << 10)
                | (r(src) << 5)
                | r(dst),
        );
    }
}

/// The `size` and `opc` fields of a float load or store of `width`.
fn fsize(width: Width, load: bool) -> (u32, u32) {
    let opc = u32::from(load);

    match width {
        Width::B1 => (0, opc),
        Width::B2 => (1, opc),
        Width::B4 => (2, opc),
        Width::B8 => (3, opc),
        Width::B16 => (0, opc | 2),
    }
}
