//! AVX-512 op-mask register instructions. The last letter is the number of mask bits.
use super::row::Map::{M0F, M3A};
use super::row::Pp::{F2, Np, P66};
use super::row::Space::Vex;
use super::row::W::{W0, W1};
use super::row::{Enc, Pp, Row, W};
use super::sem::{KOp, Logic, Sem, Ty};

/// `b`, `w`, `d` and `q`: the lane type, its letter and the prefix and `W` that select it.
const SIZES: [(Ty, &str, Pp, W); 4] = [
    (Ty::I8, "b", P66, W0),
    (Ty::I16, "w", Np, W0),
    (Ty::I32, "d", P66, W1),
    (Ty::I64, "q", Np, W1),
];

/// The feature of an operation at this width: `dq` for the byte forms, `w` for the word forms.
fn feature(op: KOp, ty: Ty) -> &'static str {
    match (op, ty) {
        (KOp::Add | KOp::Test, Ty::I8 | Ty::I16) | (_, Ty::I8) => "AVX512DQ",
        (_, Ty::I16) => "AVX512F",
        _ => "AVX512BW",
    }
}

fn row(name: String, op: KOp, ty: Ty, encs: Vec<Enc>) -> Row {
    Row {
        name: name.into(),
        sem: Sem::Mask(op, ty),
        encs,
    }
}

pub(super) fn rows(out: &mut Vec<Row>) {
    for (ty, letter, pp, w) in SIZES {
        // `kmov` between a mask register or memory, and between a general register.
        let gpr = match ty {
            Ty::I8 => (P66, W0),
            Ty::I16 => (Np, W0),
            Ty::I32 => (F2, W0),
            _ => (F2, W1),
        };
        let mov = |pp, w, op| Enc::new(Vex, feature(KOp::Mov, ty), pp, M0F, op).w(w);

        out.push(row(
            format!("kmov{letter}"),
            KOp::Mov,
            ty,
            vec![
                mov(pp, w, 0x90),
                mov(pp, w, 0x91).lay(super::row::Layout::Mr),
                mov(gpr.0, gpr.1, 0x92),
                mov(gpr.0, gpr.1, 0x93),
            ],
        ));

        for (stem, op, opcode, two_sources) in [
            ("kand", KOp::Bin(Logic::And), 0x41, true),
            ("kandn", KOp::AndNot, 0x42, true),
            ("knot", KOp::Not, 0x44, false),
            ("kor", KOp::Bin(Logic::Or), 0x45, true),
            ("kxnor", KOp::Xnor, 0x46, true),
            ("kxor", KOp::Bin(Logic::Xor), 0x47, true),
            ("kadd", KOp::Add, 0x4a, true),
            ("kortest", KOp::OrTest, 0x98, false),
            ("ktest", KOp::Test, 0x99, false),
        ] {
            let mut enc = Enc::new(Vex, feature(op, ty), pp, M0F, opcode).w(w);

            if two_sources {
                enc = enc.l1();
            }

            out.push(row(format!("{stem}{letter}"), op, ty, vec![enc]));
        }

        let (narrow_w, wide) = match ty {
            Ty::I8 => (W0, false),
            Ty::I16 => (W1, false),
            Ty::I32 => (W0, true),
            _ => (W1, true),
        };

        for (stem, op, opcode) in [
            ("kshiftr", KOp::ShiftRight, 0x30),
            ("kshiftl", KOp::ShiftLeft, 0x32),
        ] {
            out.push(row(
                format!("{stem}{letter}"),
                op,
                ty,
                vec![
                    Enc::new(Vex, feature(op, ty), P66, M3A, opcode + u8::from(wide))
                        .w(narrow_w)
                        .imm(1),
                ],
            ));
        }
    }

    for (name, ty, pp, w) in [
        ("kunpckbw", Ty::I16, P66, W0),
        ("kunpckwd", Ty::I32, Np, W0),
        ("kunpckdq", Ty::I64, Np, W1),
    ] {
        out.push(row(
            name.to_owned(),
            KOp::Unpack,
            ty,
            vec![
                Enc::new(Vex, feature(KOp::Unpack, ty), pp, M0F, 0x4b)
                    .w(w)
                    .l1(),
            ],
        ));
    }
}
