//! Integer lane arithmetic and tests.
use super::super::packed::Packed;
use super::super::row::Map;
use super::super::row::Map::{M0F, M3A, M38};
use super::super::row::Pp::{F2, P66};
use super::super::row::W::{W0, W1};
use super::super::sem::{B2, Lane, Ty, VOp};
use super::{LANES, Rows, byte_word, code, evex, lane_w, sse};

/// The entry of a size family that the code generator's instruction defines.
const fn sse2(op: Packed) -> (Option<&'static str>, Map, u8) {
    (Some("SSE2"), op.enc().map, op.enc().op)
}

pub(super) fn integer_math(r: &mut Rows) {
    // Bitwise: the legacy and VEX forms, then the AVX-512 ones by lane size.
    for (name, lane, op) in [
        ("pand", Lane::And, Packed::Pand.enc().op),
        ("pandn", Lane::AndNot, Packed::Pandn.enc().op),
        ("por", Lane::Or, Packed::Por.enc().op),
        ("pxor", Lane::Xor, Packed::Pxor.enc().op),
    ] {
        let kind = VOp::Lanes(lane, Ty::I64, false);

        r.add(
            name,
            kind,
            sse("SSE2", true, (P66, M0F, op)).wide("AVX512F", W1),
        );

        for (suffix, w) in [("d", W0), ("q", W1)] {
            r.add(
                format!("{name}{suffix}"),
                kind,
                evex("AVX512F", (P66, M0F, op)).w(w),
            );
        }
    }

    r.add(
        "pmullw",
        VOp::Lanes(Lane::Mul, Ty::I16, false),
        sse("SSE2", true, code(Packed::Pmullw.enc())).wide("AVX512BW", W0),
    );
    r.add(
        "pmulld",
        VOp::Lanes(Lane::Mul, Ty::I32, false),
        sse("SSE4_1", true, (P66, M38, 0x40)).wide("AVX512F", W0),
    );
    r.add(
        "pmullq",
        VOp::Lanes(Lane::Mul, Ty::I64, false),
        evex("AVX512DQ", (P66, M38, 0x40)).w(W1),
    );

    // Byte, word, dword and qword: feature and opcode. `None`: the AVX-512 form only.
    type Sized = [(Option<&'static str>, Map, u8); 4];
    let families: [(&str, Lane, Sized); 8] = [
        (
            "padd",
            Lane::Add,
            [
                sse2(Packed::Paddb),
                sse2(Packed::Paddw),
                sse2(Packed::Paddd),
                sse2(Packed::Paddq),
            ],
        ),
        (
            "psub",
            Lane::Sub,
            [
                sse2(Packed::Psubb),
                sse2(Packed::Psubw),
                sse2(Packed::Psubd),
                sse2(Packed::Psubq),
            ],
        ),
        (
            "pcmpeq",
            Lane::CmpEq,
            [
                sse2(Packed::Pcmpeqb),
                sse2(Packed::Pcmpeqw),
                sse2(Packed::Pcmpeqd),
                (Some("SSE4_1"), M38, 0x29),
            ],
        ),
        (
            "pcmpgt",
            Lane::CmpGt,
            [
                sse2(Packed::Pcmpgtb),
                sse2(Packed::Pcmpgtw),
                sse2(Packed::Pcmpgtd),
                (Some("SSE4_2"), M38, 0x37),
            ],
        ),
        (
            "pmins",
            Lane::MinS,
            [
                (Some("SSE4_1"), M38, 0x38),
                sse2(Packed::Pminsw),
                (Some("SSE4_1"), M38, 0x39),
                (None, M38, 0x39),
            ],
        ),
        (
            "pmaxs",
            Lane::MaxS,
            [
                (Some("SSE4_1"), M38, 0x3c),
                sse2(Packed::Pmaxsw),
                (Some("SSE4_1"), M38, 0x3d),
                (None, M38, 0x3d),
            ],
        ),
        (
            "pminu",
            Lane::MinU,
            [
                sse2(Packed::Pminub),
                (Some("SSE4_1"), M38, 0x3a),
                (Some("SSE4_1"), M38, 0x3b),
                (None, M38, 0x3b),
            ],
        ),
        (
            "pmaxu",
            Lane::MaxU,
            [
                sse2(Packed::Pmaxub),
                (Some("SSE4_1"), M38, 0x3e),
                (Some("SSE4_1"), M38, 0x3f),
                (None, M38, 0x3f),
            ],
        ),
    ];

    for (stem, lane, sizes) in families {
        for ((ty, letter), (feature, map, op)) in LANES.into_iter().zip(sizes) {
            let code = (P66, map, op);
            let wide = byte_word(ty, "AVX512BW", "AVX512F");
            let set = match feature {
                Some(feature) => sse(feature, true, code).wide(wide, lane_w(ty)),
                None => evex(wide, code).w(W1),
            };

            r.add(format!("{stem}{letter}"), VOp::Lanes(lane, ty, false), set);
        }
    }

    for ((ty, letter), op) in LANES.into_iter().zip([0x1c, 0x1d, 0x1e, 0x1f]) {
        let code = (P66, M38, op);
        let set = if ty == Ty::I64 {
            evex("AVX512F", code).w(W1)
        } else {
            sse("SSSE3", true, code).wide(byte_word(ty, "AVX512BW", "AVX512F"), W0)
        };

        r.add(format!("pabs{letter}"), VOp::Abs(ty), set);
    }

    named_binary(r);
    dot_products(r);
}

fn named_binary(r: &mut Rows) {
    for (name, b, ty, op) in [
        ("paddsb", B2::AddSatS, Ty::I8, 0xec),
        ("paddsw", B2::AddSatS, Ty::I16, 0xed),
        ("paddusb", B2::AddSatU, Ty::I8, Packed::Paddusb.enc().op),
        ("paddusw", B2::AddSatU, Ty::I16, 0xdd),
        ("psubsb", B2::SubSatS, Ty::I8, 0xe8),
        ("psubsw", B2::SubSatS, Ty::I16, 0xe9),
        ("psubusb", B2::SubSatU, Ty::I8, 0xd8),
        ("psubusw", B2::SubSatU, Ty::I16, 0xd9),
        ("pavgb", B2::Avg, Ty::I8, 0xe0),
        ("pavgw", B2::Avg, Ty::I16, 0xe3),
        ("pmulhw", B2::MulHiS, Ty::I16, 0xe5),
        ("pmulhuw", B2::MulHiU, Ty::I16, 0xe4),
    ] {
        r.add(
            name,
            VOp::Bin(b, ty),
            sse("SSE2", true, (P66, M0F, op)).wide("AVX512BW", W0),
        );
    }

    r.add(
        "pmulhrsw",
        VOp::Bin(B2::MulHrs, Ty::I16),
        sse("SSSE3", true, (P66, M38, 0x0b)).wide("AVX512BW", W0),
    );

    for (ty, letter) in LANES {
        let name = format!("psign{letter}");
        let kind = VOp::Bin(B2::Sign, ty);

        if ty == Ty::I64 {
            continue;
        }

        let op = match ty {
            Ty::I8 => 0x08,
            Ty::I16 => 0x09,
            _ => 0x0a,
        };

        r.add(name, kind, sse("SSSE3", true, (P66, M38, op)));
    }

    for (name, kind, feature, map, op, w) in [
        (
            "pmuludq",
            VOp::MulEven(false),
            "SSE2",
            M0F,
            Packed::Pmuludq.enc().op,
            W1,
        ),
        ("pmuldq", VOp::MulEven(true), "SSE4_1", M38, 0x28, W1),
        ("pmaddwd", VOp::Pmaddwd, "SSE2", M0F, 0xf5, W0),
        ("pmaddubsw", VOp::Pmaddubsw, "SSSE3", M38, 0x04, W0),
        ("psadbw", VOp::Psadbw, "SSE2", M0F, 0xf6, W0),
    ] {
        let wide = if w == W1 {
            "AVX512F"
        } else {
            "AVX512BW"
        };

        r.add(name, kind, sse(feature, true, (P66, map, op)).wide(wide, w));
    }

    r.add(
        "mpsadbw",
        VOp::Mpsadbw,
        sse("SSE4_1", true, (P66, M3A, 0x42)).imm(),
    );

    for (name, high, op) in [("pmadd52luq", false, 0xb4), ("pmadd52huq", true, 0xb5)] {
        r.add(
            name,
            VOp::Madd52(high),
            evex("AVX512_IFMA", (P66, M38, op)).w(W1),
        );
    }

    for (name, ty, op) in [("pdpbusd", Ty::I8, 0x50), ("pdpwssd", Ty::I16, 0x52)] {
        r.add(
            name,
            VOp::DotAcc(ty),
            evex("AVX512_VNNI", (P66, M38, op)).w(W0),
        );
    }

    r.add(
        "phminposuw",
        VOp::Phminposuw,
        sse("SSE4_1", true, (P66, M38, 0x41)),
    );

    for (name, sub, saturate, ty, op) in [
        ("phaddw", false, false, Ty::I16, 0x01),
        ("phaddd", false, false, Ty::I32, 0x02),
        ("phaddsw", false, true, Ty::I16, 0x03),
        ("phsubw", true, false, Ty::I16, 0x05),
        ("phsubd", true, false, Ty::I32, 0x06),
        ("phsubsw", true, true, Ty::I16, 0x07),
    ] {
        r.add(
            name,
            VOp::Horizontal(sub, saturate, ty),
            sse("SSSE3", true, (P66, M38, op)),
        );
    }

    for (name, sub, ty, pp, op) in [
        ("haddps", false, Ty::F32, F2, 0x7c),
        ("haddpd", false, Ty::F64, P66, 0x7c),
        ("hsubps", true, Ty::F32, F2, 0x7d),
        ("hsubpd", true, Ty::F64, P66, 0x7d),
    ] {
        r.add(
            name,
            VOp::Horizontal(sub, false, ty),
            sse("SSE3", false, (pp, M0F, op)),
        );
    }

    for (name, ty, pp) in [("addsubps", Ty::F32, F2), ("addsubpd", Ty::F64, P66)] {
        r.add(name, VOp::AddSub(ty), sse("SSE3", false, (pp, M0F, 0xd0)));
    }
}

fn dot_products(r: &mut Rows) {
    for (name, ty, op) in [("dpps", Ty::F32, 0x40), ("dppd", Ty::F64, 0x41)] {
        r.add(
            name,
            VOp::Dp(ty),
            sse("SSE4_1", false, (P66, M3A, op)).imm(),
        );
    }

    r.add("ptest", VOp::Ptest, sse("SSE4_1", true, (P66, M38, 0x17)));

    for (name, explicit, mask, op) in [
        ("pcmpestrm", true, true, 0x60),
        ("pcmpestri", true, false, 0x61),
        ("pcmpistrm", false, true, 0x62),
        ("pcmpistri", false, false, 0x63),
    ] {
        r.add(
            name,
            VOp::Pcmpstr(explicit, mask),
            sse("SSE4_2", false, (P66, M3A, op)).imm(),
        );
    }

    for (name, ty, w) in [("pternlogd", Ty::I32, W0), ("pternlogq", Ty::I64, W1)] {
        r.add(
            name,
            VOp::Ternlog(ty),
            evex("AVX512F", (P66, M3A, 0x25)).w(w).imm(),
        );
    }
}
