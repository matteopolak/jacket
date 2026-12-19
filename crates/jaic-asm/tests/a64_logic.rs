//! Ours: the parts of the arm64 encoder a fixture row cannot show: every bitmask immediate, the `mov` sequences,
//! how far a branch reaches, which relocations a symbol use records and how the frame size is patched in.
#![allow(
    clippy::disallowed_methods,
    reason = "machine code is little-endian whatever the host is"
)]

mod a64_common;

use std::collections::BTreeSet;

use jaic_asm::a64::{
    Asm, Cond, Emit, Gpr, Logic, MovOp, Size, add_imm_ok, logical_imm, logical_imm_ok, mov_sequence,
};
use jaic_asm::{AsmError, Code, CodeReloc, Product};
use jaic_object::{RelocKind, SymId};

/// The value `DecodeBitMasks` of the Arm ARM gives for `n:immr:imms` in a register of `bits` bits.
fn decode(bits: u32, n: u32, immr: u32, imms: u32) -> Option<u64> {
    let combined = (n << 6) | (!imms & 0x3f);

    if combined == 0 {
        return None;
    }

    let len = combined.ilog2();
    let esize = 1u32 << len;

    if esize > bits {
        return None;
    }

    let levels = esize - 1;
    let s = imms & levels;
    let rot = immr & levels;

    if s == levels {
        return None;
    }

    let ones = (1u64 << (s + 1)) - 1;
    let mask = if esize == 64 {
        u64::MAX
    } else {
        (1u64 << esize) - 1
    };
    let rotated = if rot == 0 {
        ones
    } else {
        ((ones >> rot) | (ones << (esize - rot))) & mask
    };
    let mut value = 0u64;

    for k in 0..bits / esize {
        value |= rotated << (k * esize);
    }

    Some(value)
}

/// Every bitmask immediate of a register of `bits` bits, by decoding every `n:immr:imms`.
fn all_patterns(bits: u32) -> BTreeSet<u64> {
    let mut set = BTreeSet::new();

    for n in 0..2 {
        for immr in 0..64 {
            for imms in 0..64 {
                if let Some(v) = decode(bits, n, immr, imms) {
                    set.insert(v);
                }
            }
        }
    }

    set
}

fn word(f: impl FnOnce(&mut Asm)) -> u32 {
    let mut a = Asm::default();

    f(&mut a);
    a.resolve().unwrap();
    a.buf.read_u32(0)
}

#[test]
fn there_are_5334_bitmask_immediates_and_each_one_encodes_back() {
    let x = all_patterns(64);
    let w = all_patterns(32);

    assert_eq!(x.len(), 5334);
    assert_eq!(w.len(), 1302);

    for &v in &x {
        let (n, immr, imms) = logical_imm(Size::X, v).unwrap_or_else(|| panic!("{v:#x}"));

        assert_eq!(
            decode(64, n.into(), immr.into(), imms.into()),
            Some(v),
            "{v:#x}"
        );
    }

    for &v in &w {
        let (n, immr, imms) = logical_imm(Size::W, v).unwrap_or_else(|| panic!("{v:#x}"));

        assert_eq!(n, 0);
        assert_eq!(
            decode(32, n.into(), immr.into(), imms.into()),
            Some(v),
            "{v:#x}"
        );
    }
}

#[test]
fn the_encoder_writes_every_bitmask_immediate_in_the_instruction_fields() {
    for (size, bits) in [(Size::X, 64), (Size::W, 32)] {
        for v in all_patterns(bits) {
            let w = word(|a| a.logic_ri(Logic::Orr, size, Gpr(3), Gpr(4), v));
            let n = (w >> 22) & 1;
            let immr = (w >> 16) & 0x3f;
            let imms = (w >> 10) & 0x3f;

            assert_eq!(w >> 31, u32::from(size == Size::X));
            assert_eq!(w & 0x7f80_0000, 0x3200_0000);
            assert_eq!(decode(bits, n, immr, imms), Some(v), "{v:#x}");
            assert_eq!((w >> 5) & 31, 4);
            assert_eq!(w & 31, 3);
        }
    }
}

#[test]
fn only_bitmask_immediates_are_accepted() {
    let x = all_patterns(64);
    let w = all_patterns(32);
    // A fixed pseudo-random walk, plus values next to every pattern.
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut values = vec![0, u64::MAX, 1 << 32, 0xffff_ffff_0000_0000];

    for _ in 0..200_000 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        values.push(state);
        values.push(state & (state >> 3));
    }

    for &p in x.iter().step_by(7) {
        values.extend([p ^ 1, p.rotate_left(1) ^ (1 << 40)]);
    }

    for v in values {
        assert_eq!(logical_imm_ok(Size::X, v), x.contains(&v), "{v:#x}");
        assert_eq!(logical_imm_ok(Size::W, v), w.contains(&v), "{v:#x} as w");
    }
}

/// Runs a `mov` sequence on a register the way the hardware does.
fn run(size: Size, imm: u64) -> u64 {
    let mut value = 0u64;

    for piece in mov_sequence(size, imm) {
        let field = u64::from(piece.imm16) << piece.shift;

        match piece.op {
            MovOp::Z => value = field,
            MovOp::N => value = !field,
            MovOp::K => value = (value & !(0xffffu64 << piece.shift)) | field,
        }
    }

    if size == Size::W {
        value &= 0xffff_ffff;
    }

    value
}

#[test]
fn a_mov_sequence_builds_its_constant_in_the_fewest_instructions() {
    let mut state = 0x1234_5678_9abc_def1u64;
    let mut values = vec![
        0,
        1,
        u64::MAX,
        0xffff,
        0x1_0000,
        0xffff_0000_0000_ffff,
        1 << 63,
    ];

    for _ in 0..100_000 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        // Keep some halfwords at the fill values so the short forms are hit often.
        let mask = [0u64, 0xffff, state][(state >> 60) as usize % 3];
        let at = (state >> 20) % 4 * 16;

        values.push(state);
        values.push((state & !(0xffffu64 << at)) | (mask & 0xffff) << at);
        values.push(!(state & 0xffff));
    }

    for v in values {
        for (size, n) in [(Size::X, 4), (Size::W, 2)] {
            let v = if size == Size::W {
                v & 0xffff_ffff
            } else {
                v
            };
            let zeros = (0..n).filter(|i| (v >> (16 * i)) as u16 == 0).count();
            let ones = (0..n).filter(|i| (v >> (16 * i)) as u16 == 0xffff).count();
            let best = (n - zeros.max(ones)).max(1);

            assert_eq!(run(size, v), v, "{v:#x}");
            assert_eq!(mov_sequence(size, v).len(), best, "{v:#x} {size:?}");
        }
    }
}

#[test]
fn add_sub_immediates_are_twelve_bits_optionally_shifted() {
    let mut a = Asm::default();

    assert_eq!(add_imm_ok(0xfff), Some((0xfff, false)));
    assert_eq!(add_imm_ok(0x00ff_f000), Some((0xfff, true)));
    assert_eq!(add_imm_ok(0x0100_0000), None);
    a.add_sub_ri(
        jaic_asm::a64::AddSub::Add,
        false,
        Size::X,
        Gpr::SP,
        Gpr::SP,
        0xfff,
        true,
    );
    assert_eq!(a.buf.read_u32(0), 0x917f_ffff);
}

fn imm_field(word: u32, bits: u32, shift: u32) -> i64 {
    let raw = i64::from((word >> shift) & ((1 << bits) - 1));

    if raw >= 1 << (bits - 1) {
        raw - (1 << bits)
    } else {
        raw
    }
}

/// An instruction at the start, then `gap` bytes of zeros, then the bound label: the instruction's
/// word and whether the label resolved.
fn forward(
    gap: usize,
    branch: impl FnOnce(&mut Asm, jaic_asm::Label),
) -> (u32, Result<(), AsmError>) {
    let mut a = Asm::default();
    let l = a.label();

    branch(&mut a, l);

    for _ in 0..gap / 1024 {
        a.buf.put(&[0; 1024]);
    }

    a.bind(l);
    let r = a.resolve();

    (a.buf.read_u32(0), r)
}

/// The same, with the label first and the instruction `gap` bytes later.
fn backward(
    gap: usize,
    branch: impl FnOnce(&mut Asm, jaic_asm::Label),
) -> (u32, Result<(), AsmError>) {
    let mut a = Asm::default();
    let l = a.label();

    a.bind(l);

    for _ in 0..gap / 1024 {
        a.buf.put(&[0; 1024]);
    }

    let at = a.buf.pos();

    branch(&mut a, l);
    let r = a.resolve();

    (a.buf.read_u32(at), r)
}

#[test]
fn b_reaches_128_mib_each_way() {
    let b = |a: &mut Asm, l| a.b(l);
    let (w, r) = forward((1 << 27) - 1024, b);

    // The label is the instruction's own word plus the gap away: (2^27 - 1024 + 4) / 4 words.
    r.unwrap();
    assert_eq!(imm_field(w, 26, 0), (1 << 25) - 256 + 1);

    // The last reachable word is 4 bytes before 128 MiB: put it in by hand.
    let mut a = Asm::default();
    let l = a.label();

    a.b(l);
    a.buf.put(&vec![0; (1 << 27) - 4]);
    a.bind(l);
    assert_eq!(a.buf.pos(), 1 << 27);
    a.resolve().unwrap_err();

    let mut a = Asm::default();
    let l = a.label();

    a.b(l);
    a.buf.put(&vec![0; (1 << 27) - 8]);
    a.bind(l);
    a.resolve().unwrap();
    assert_eq!(imm_field(a.buf.read_u32(0), 26, 0), (1 << 25) - 1);

    let (w, r) = backward(1 << 27, b);

    r.unwrap();
    assert_eq!(imm_field(w, 26, 0), -(1 << 25));

    let (_, r) = backward((1 << 27) + 1024, b);

    assert!(matches!(r, Err(AsmError::OutOfRange { .. })));
}

#[test]
fn conditional_branches_reach_one_mebibyte_each_way() {
    type Branch = fn(&mut Asm, jaic_asm::Label);
    let cases: [(&str, Branch); 3] = [
        ("b.cond", |a, l| a.b_cond(Cond::Ne, l)),
        ("cbz", |a, l| a.cbz(Size::X, Gpr(5), l)),
        ("cbnz", |a, l| a.cbnz(Size::W, Gpr(5), l)),
    ];

    for (name, f) in cases {
        let mut a = Asm::default();
        let l = a.label();

        f(&mut a, l);
        a.buf.put(&vec![0; (1 << 20) - 8]);
        a.bind(l);
        a.resolve().unwrap();
        assert_eq!(imm_field(a.buf.read_u32(0), 19, 5), (1 << 18) - 1, "{name}");

        let (_, r) = forward(1 << 20, f);

        assert!(matches!(r, Err(AsmError::OutOfRange { .. })), "{name}");

        let (w, r) = backward(1 << 20, f);

        r.unwrap();
        assert_eq!(imm_field(w, 19, 5), -(1 << 18), "{name}");

        let (_, r) = backward((1 << 20) + 1024, f);

        assert!(matches!(r, Err(AsmError::OutOfRange { .. })), "{name}");
    }
}

#[test]
fn test_and_branch_reaches_32_kib_each_way() {
    let cases: [fn(&mut Asm, jaic_asm::Label); 2] =
        [|a, l| a.tbz(Gpr(1), 40, l), |a, l| a.tbnz(Gpr(1), 3, l)];

    for f in cases {
        let mut a = Asm::default();
        let l = a.label();

        f(&mut a, l);
        a.buf.put(&vec![0; (1 << 15) - 8]);
        a.bind(l);
        a.resolve().unwrap();
        assert_eq!(imm_field(a.buf.read_u32(0), 14, 5), (1 << 13) - 1);

        let (_, r) = forward(1 << 15, f);

        assert!(matches!(r, Err(AsmError::OutOfRange { .. })));

        let (w, r) = backward(1 << 15, f);

        r.unwrap();
        assert_eq!(imm_field(w, 14, 5), -(1 << 13));
    }
}

#[test]
fn a_label_never_bound_is_reported() {
    let mut a = Asm::default();
    let l = a.label();

    a.b(l);
    assert_eq!(a.resolve(), Err(AsmError::Unbound(l)));
}

fn relocs(f: impl FnOnce(&mut Asm)) -> (Vec<u8>, Vec<CodeReloc>) {
    let mut a = Asm::default();

    a.nop();
    f(&mut a);
    let Product::Bytes {
        bytes,
        relocs,
    } = a.product()
    else {
        unreachable!()
    };

    (bytes.to_vec(), relocs.to_vec())
}

#[test]
fn symbol_uses_record_one_relocation_per_instruction() {
    let s = SymId(9);
    let (bytes, rs) = relocs(|a| a.bl_sym(s));

    assert_eq!(bytes[4..], 0x9400_0000u32.to_le_bytes());
    assert_eq!(
        rs,
        [CodeReloc {
            at: 4,
            kind: RelocKind::A64Call26,
            sym: s,
            addend: 0
        }]
    );

    let (bytes, rs) = relocs(|a| a.adrp_add_sym(Gpr(7), s, -24));

    assert_eq!(bytes[4..8], 0x9000_0007u32.to_le_bytes());
    assert_eq!(bytes[8..], 0x9100_00e7u32.to_le_bytes());
    assert_eq!(
        rs,
        [
            CodeReloc {
                at: 4,
                kind: RelocKind::A64Page21,
                sym: s,
                addend: -24
            },
            CodeReloc {
                at: 8,
                kind: RelocKind::A64PageOff12 {
                    scale: 1
                },
                sym: s,
                addend: -24
            }
        ]
    );

    let (bytes, rs) = relocs(|a| a.adrp_ldr_got(Gpr(30), s));

    assert_eq!(bytes[4..8], 0x9000_001eu32.to_le_bytes());
    assert_eq!(bytes[8..], 0xf940_03de_u32.to_le_bytes());
    assert_eq!(
        rs,
        [
            CodeReloc {
                at: 4,
                kind: RelocKind::A64GotPage21,
                sym: s,
                addend: 0
            },
            CodeReloc {
                at: 8,
                kind: RelocKind::A64GotPageOff12,
                sym: s,
                addend: 0
            }
        ]
    );
}

#[test]
fn the_frame_size_is_patched_into_both_instructions() {
    for size in [0u32, 1, 0xfff, 0x1000, 0x0001_2345, 0x00ff_ffff] {
        let mut a = Asm::default();

        a.nop();
        let token = a.sub_sp_patchable();

        a.ret();
        assert_eq!(token, 4);
        assert_eq!(a.buf.read_u32(4), 0xd140_03ff);
        assert_eq!(a.buf.read_u32(8), 0xd100_03ff);
        a.patch_frame(token, size);
        assert_eq!(a.buf.read_u32(4), 0xd140_03ff | ((size >> 12) << 10));
        assert_eq!(a.buf.read_u32(8), 0xd100_03ff | ((size & 0xfff) << 10));
        assert_eq!(a.buf.read_u32(12), 0xd65f_03c0);
        // Patching twice rewrites rather than ors.
        a.patch_frame(token, 5);
        assert_eq!(a.buf.read_u32(4), 0xd140_03ff);
        assert_eq!(a.buf.read_u32(8), 0xd100_03ff | (5 << 10));
    }
}

#[test]
#[should_panic(expected = "at most 16 MiB")]
fn a_frame_of_16_mib_does_not_fit() {
    let mut a = Asm::default();
    let token = a.sub_sp_patchable();

    a.patch_frame(token, 1 << 24);
}

#[test]
fn clear_starts_the_next_function_over() {
    let mut a = Asm::default();
    let l = a.label();

    a.bind(l);
    a.bl_sym(SymId(1));
    assert_eq!(a.pos(), 4);
    a.clear();
    assert_eq!(a.pos(), 0);

    let l = a.label();

    assert_eq!(l.index(), 0);
    a.b(l);
    a.bind(l);
    a.resolve().unwrap();

    let Product::Bytes {
        bytes,
        relocs,
    } = a.product()
    else {
        unreachable!()
    };

    assert_eq!(bytes, 0x1400_0001u32.to_le_bytes());
    assert!(relocs.is_empty());
}

#[test]
fn registers_31_are_the_stack_pointer_or_the_zero_register_as_each_instruction_says() {
    use jaic_asm::a64::{AddSub, Mem};

    // `mov sp, x1` and `mov x0, sp` are `add ..., #0`; `mov x0, x1` is `orr`.
    assert_eq!(word(|a| a.mov_rr(Size::X, Gpr::SP, Gpr(1))), 0x9100_003f);
    assert_eq!(word(|a| a.mov_rr(Size::X, Gpr(0), Gpr::SP)), 0x9100_03e0);
    assert_eq!(word(|a| a.mov_rr(Size::X, Gpr(0), Gpr(1))), 0xaa01_03e0);
    // `add x0, sp, x1` is the extended form; `adds x0, x2, x1` is the shifted one.
    assert_eq!(
        word(|a| a.add_sub_rr(AddSub::Add, false, Size::X, Gpr(0), Gpr::SP, Gpr(1))),
        0x8b21_63e0
    );
    assert_eq!(
        word(|a| a.add_sub_rr(AddSub::Add, true, Size::X, Gpr(0), Gpr(2), Gpr(1))),
        0xab01_0040
    );
    // A store of the zero register through the stack pointer.
    assert_eq!(
        word(|a| a.store(jaic_asm::a64::Width::B8, Gpr::ZR, &Mem::offset(Gpr::SP, 8))),
        0xf900_07ff
    );
}
