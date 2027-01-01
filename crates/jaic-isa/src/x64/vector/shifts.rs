//! Shifts and rotates.
use super::super::packed::PackedShift;
use super::super::row::Layout::Vm;
use super::super::row::Map::{M0F, M38};
use super::super::row::Pp::P66;
use super::super::row::W::{W0, W1};
use super::super::sem::{B2, Shift, Ty, VOp};
use super::{LANES, Rows, byte_word, evex, lane_w, sse, vex};

pub(super) fn shifts(r: &mut Rows) {
    // By the low qword of a register or memory, and by an immediate (`/digit`).
    for (name, kind, ty, op, group, digit) in [
        (
            "psllw",
            Shift::Left,
            Ty::I16,
            0xf1,
            PackedShift::Psllw.enc().op,
            PackedShift::Psllw.enc().ext,
        ),
        ("pslld", Shift::Left, Ty::I32, 0xf2, 0x72, 6),
        (
            "psllq",
            Shift::Left,
            Ty::I64,
            0xf3,
            PackedShift::Psllq.enc().op,
            PackedShift::Psllq.enc().ext,
        ),
        (
            "psrlw",
            Shift::Logical,
            Ty::I16,
            0xd1,
            PackedShift::Psrlw.enc().op,
            PackedShift::Psrlw.enc().ext,
        ),
        ("psrld", Shift::Logical, Ty::I32, 0xd2, 0x72, 2),
        (
            "psrlq",
            Shift::Logical,
            Ty::I64,
            0xd3,
            PackedShift::Psrlq.enc().op,
            PackedShift::Psrlq.enc().ext,
        ),
        ("psraw", Shift::Arith, Ty::I16, 0xe1, 0x71, 4),
        ("psrad", Shift::Arith, Ty::I32, 0xe2, 0x72, 4),
    ] {
        let wide = byte_word(ty, "AVX512BW", "AVX512F");

        r.add(
            name,
            VOp::Shift(kind, ty),
            sse("SSE2", true, (P66, M0F, op))
                .wide(wide, lane_w(ty))
                .then(
                    sse("SSE2", true, (P66, M0F, group))
                        .wide(wide, lane_w(ty))
                        .ext(digit)
                        .lay(Vm)
                        .imm(),
                ),
        );
    }

    r.add(
        "psraq",
        VOp::Shift(Shift::Arith, Ty::I64),
        evex("AVX512F", (P66, M0F, 0xe2))
            .w(W1)
            .then(evex("AVX512F", (P66, M0F, 0x72)).w(W1).ext(4).lay(Vm).imm()),
    );

    for (name, left, digit) in [("pslldq", true, 7), ("psrldq", false, 3)] {
        r.add(
            name,
            VOp::ByteShift(left),
            sse("SSE2", true, (P66, M0F, 0x73))
                .wide("AVX512BW", W0)
                .ext(digit)
                .lay(Vm)
                .imm(),
        );
    }

    for (ty, letter) in LANES {
        let small = matches!(ty, Ty::I8 | Ty::I16);

        for (stem, b, op) in [
            ("psllv", B2::Shlv, (0x47, 0x12)),
            ("psrlv", B2::Shrv, (0x45, 0x10)),
            ("psrav", B2::Sarv, (0x46, 0x11)),
        ] {
            let name = format!("{stem}{letter}");
            let kind = VOp::Bin(b, ty);

            match ty {
                Ty::I8 => {}
                Ty::I16 => r.add(name, kind, evex("AVX512BW", (P66, M38, op.1)).w(W1)),
                Ty::I64 if b == B2::Sarv => {
                    r.add(name, kind, evex("AVX512F", (P66, M38, op.0)).w(W1));
                }
                _ => r.add(
                    name,
                    kind,
                    vex("AVX2", (P66, M38, op.0))
                        .wide("AVX512F", lane_w(ty))
                        .w(lane_w(ty)),
                ),
            }
        }

        for (stem, b, op) in [("prolv", B2::Rolv, 0x15), ("prorv", B2::Rorv, 0x14)] {
            let name = format!("{stem}{letter}");
            let set = evex("AVX512F", (P66, M38, op)).w(lane_w(ty));

            if !small {
                r.add(name, VOp::Bin(b, ty), set);
            }
        }

        for (stem, left, digit) in [("prol", true, 1), ("pror", false, 0)] {
            let name = format!("{stem}{letter}");
            let set = evex("AVX512F", (P66, M0F, 0x72))
                .w(lane_w(ty))
                .ext(digit)
                .lay(Vm)
                .imm();

            if !small {
                r.add(name, VOp::RotImm(left, ty), set);
            }
        }
    }
}
