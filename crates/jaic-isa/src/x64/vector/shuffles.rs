//! Shuffles, blends, permutes, inserts and extracts.
use super::super::packed::{Packed, PackedImm};
use super::super::row::Layout::{Is4, Mr};
use super::super::row::Map::{M0F, M3A, M38};
use super::super::row::Pp::{F2, F3, Np, P66};
use super::super::row::W::{W0, W1};
use super::super::sem::{Ty, VOp};
use super::{Rows, byte_word, evex, lane_w, legacy, sse, vex};

pub(super) fn shuffles(r: &mut Rows) {
    for (name, kind, pp) in [
        ("pshufd", VOp::Pshufd, P66),
        ("pshufhw", VOp::ShufHalf(true), F3),
        ("pshuflw", VOp::ShufHalf(false), F2),
    ] {
        r.add(
            name,
            kind,
            sse("SSE2", true, (pp, M0F, PackedImm::Pshufd.enc().op))
                .wide("AVX512F", W0)
                .imm(),
        );
    }

    r.add(
        "shufps",
        VOp::Shufps,
        sse("SSE", false, (Np, M0F, 0xc6)).wide("AVX512F", W0).imm(),
    );
    r.add(
        "shufpd",
        VOp::Shufpd,
        sse("SSE2", false, (P66, M0F, 0xc6))
            .wide("AVX512F", W1)
            .imm(),
    );
    r.add(
        "pshufb",
        VOp::Pshufb,
        sse("SSSE3", true, (P66, M38, 0x00)).wide("AVX512BW", W0),
    );
    r.add(
        "palignr",
        VOp::Palignr,
        sse("SSSE3", true, (P66, M3A, 0x0f))
            .wide("AVX512BW", W0)
            .imm(),
    );

    for (stem, ty, w) in [("alignd", Ty::I32, W0), ("alignq", Ty::I64, W1)] {
        let set = evex("AVX512F", (P66, M3A, 0x03)).w(w).imm();

        r.add(stem, VOp::Valign(ty), set);
    }

    for (name, high, ty, pp, op) in [
        ("unpcklps", false, Ty::I32, Np, 0x14),
        ("unpckhps", true, Ty::I32, Np, 0x15),
        ("unpcklpd", false, Ty::I64, P66, 0x14),
        ("unpckhpd", true, Ty::I64, P66, 0x15),
    ] {
        let feature = if pp == Np {
            "SSE"
        } else {
            "SSE2"
        };

        r.add(
            name,
            VOp::Unpack(high, ty),
            sse(feature, false, (pp, M0F, op)).wide("AVX512F", lane_w(ty)),
        );
    }

    for (name, high, ty, op) in [
        ("punpcklbw", false, Ty::I8, Packed::Punpcklbw.enc().op),
        ("punpcklwd", false, Ty::I16, Packed::Punpcklwd.enc().op),
        ("punpckldq", false, Ty::I32, Packed::Punpckldq.enc().op),
        ("punpcklqdq", false, Ty::I64, Packed::Punpcklqdq.enc().op),
        ("punpckhbw", true, Ty::I8, Packed::Punpckhbw.enc().op),
        ("punpckhwd", true, Ty::I16, 0x69),
        ("punpckhdq", true, Ty::I32, 0x6a),
        ("punpckhqdq", true, Ty::I64, 0x6d),
    ] {
        r.add(
            name,
            VOp::Unpack(high, ty),
            sse("SSE2", true, (P66, M0F, op))
                .wide(byte_word(ty, "AVX512BW", "AVX512F"), lane_w(ty)),
        );
    }

    blends(r);
    permutes(r);
}

fn blends(r: &mut Rows) {
    r.add(
        "pblendw",
        VOp::BlendImm(Ty::I16),
        sse("SSE4_1", true, (P66, M3A, 0x0e)).imm(),
    );
    r.add(
        "pblendd",
        VOp::BlendImm(Ty::I32),
        vex("AVX2", (P66, M3A, 0x02)).w(W0).imm(),
    );

    for (name, ty, op) in [("blendps", Ty::I32, 0x0c), ("blendpd", Ty::I64, 0x0d)] {
        r.add(
            name,
            VOp::BlendImm(ty),
            sse("SSE4_1", false, (P66, M3A, op)).imm(),
        );
    }

    // The legacy forms take `xmm0` as the selector; VEX names it in the immediate.
    for (name, ty, int, old, new) in [
        ("pblendvb", Ty::I8, true, 0x10, 0x4c),
        ("blendvps", Ty::I32, false, 0x14, 0x4a),
        ("blendvpd", Ty::I64, false, 0x15, 0x4b),
    ] {
        r.add(
            name,
            VOp::BlendVar(ty),
            legacy("SSE4_1", (P66, M38, old)).then(
                vex(
                    if int {
                        "AVX2"
                    } else {
                        "AVX"
                    },
                    (P66, M3A, new),
                )
                .w(W0)
                .lay(Is4),
            ),
        );
    }

    for (name, ty, op, w) in [
        ("blendmps", Ty::I32, 0x65, W0),
        ("blendmpd", Ty::I64, 0x65, W1),
        ("pblendmb", Ty::I8, 0x66, W0),
        ("pblendmw", Ty::I16, 0x66, W1),
        ("pblendmd", Ty::I32, 0x64, W0),
        ("pblendmq", Ty::I64, 0x64, W1),
    ] {
        r.add(
            name,
            VOp::BlendMask(ty),
            evex(byte_word(ty, "AVX512BW", "AVX512F"), (P66, M38, op)).w(w),
        );
    }
}

fn permutes(r: &mut Rows) {
    r.add(
        "permb",
        VOp::Perm(Ty::I8),
        evex("AVX512VBMI", (P66, M38, 0x8d)).w(W0),
    );
    r.add(
        "permw",
        VOp::Perm(Ty::I16),
        evex("AVX512BW", (P66, M38, 0x8d)).w(W1),
    );
    r.add(
        "permd",
        VOp::Perm(Ty::I32),
        vex("AVX2", (P66, M38, 0x36)).wide("AVX512F", W0).w(W0),
    );
    r.add(
        "permps",
        VOp::Perm(Ty::I32),
        vex("AVX2", (P66, M38, 0x16)).wide("AVX512F", W0).w(W0),
    );

    // With an immediate, then with a vector of indices (AVX-512).
    for (name, ty, imm, index) in [
        ("permq", Ty::I64, 0x00, 0x36),
        ("permpd", Ty::I64, 0x01, 0x16),
    ] {
        r.add(
            name,
            VOp::Perm(ty),
            vex("AVX2", (P66, M3A, imm))
                .wide("AVX512F", W1)
                .w(W1)
                .imm()
                .then(evex("AVX512F", (P66, M38, index)).w(W1)),
        );
    }

    for (name, ty, imm, control, w) in [
        ("permilps", Ty::I32, 0x04, 0x0c, W0),
        ("permilpd", Ty::I64, 0x05, 0x0d, W1),
    ] {
        r.add(
            name,
            VOp::PermilImm(ty),
            vex("AVX", (P66, M3A, imm))
                .w(W0)
                .then(evex("AVX512F", (P66, M3A, imm)).w(w))
                .imm()
                .then(vex("AVX", (P66, M38, control)).w(W0))
                .then(evex("AVX512F", (P66, M38, control)).w(w)),
        );
    }

    for (name, feature, op) in [("perm2i128", "AVX2", 0x46), ("perm2f128", "AVX", 0x06)] {
        r.add(
            name,
            VOp::Perm2x128,
            vex(feature, (P66, M3A, op)).w(W0).imm(),
        );
    }

    for (name, inverted, base) in [("permt2", false, 0x7d), ("permi2", true, 0x75)] {
        for (suffix, ty, op, w) in [
            ("b", Ty::I8, 0, W0),
            ("w", Ty::I16, 0, W1),
            ("d", Ty::I32, 1, W0),
            ("q", Ty::I64, 1, W1),
            ("ps", Ty::I32, 2, W0),
            ("pd", Ty::I64, 2, W1),
        ] {
            let feature = match ty {
                Ty::I8 => "AVX512VBMI",
                Ty::I16 => "AVX512BW",
                _ => "AVX512F",
            };

            r.add(
                format!("{name}{suffix}"),
                VOp::PermTwo(ty, inverted),
                evex(feature, (P66, M38, base + op)).w(w),
            );
        }
    }

    for (stem, op) in [("shufi", 0x43), ("shuff", 0x23)] {
        for (suffix, ty, w) in [("32x4", Ty::I32, W0), ("64x2", Ty::I64, W1)] {
            r.add(
                format!("{stem}{suffix}"),
                VOp::Shuf128(ty),
                evex("AVX512F", (P66, M3A, op)).w(w).imm(),
            );
        }
    }
}

pub(super) fn inserts(r: &mut Rows) {
    // Chunk inserts and extracts: the integer opcode, then the float one 0x20 below.
    for (kind, int_base) in [("i", 0x38), ("f", 0x18)] {
        for (suffix, bytes, ty, offset, w) in [
            ("128", 16, Ty::I32, 0, W0),
            ("32x4", 16, Ty::I32, 0, W0),
            ("64x2", 16, Ty::I64, 0, W1),
            ("32x8", 32, Ty::I32, 2, W0),
            ("64x4", 32, Ty::I64, 2, W1),
        ] {
            let feature = match suffix {
                "128" if kind == "f" => "AVX",
                "128" => "AVX2",
                "32x8" | "64x2" => "AVX512DQ",
                _ => "AVX512F",
            };

            for (stem, extract) in [("insert", false), ("extract", true)] {
                let code = (P66, M3A, int_base + offset + u8::from(extract));
                let set = if suffix == "128" {
                    vex(feature, code)
                } else {
                    evex(feature, code)
                };
                let op = if extract {
                    VOp::Extract(bytes, ty)
                } else {
                    VOp::Insert(bytes, ty)
                };
                let set = set.w(w).imm();

                r.add(
                    format!("{stem}{kind}{suffix}"),
                    op,
                    if extract {
                        set.lay(Mr)
                    } else {
                        set
                    },
                );
            }
        }
    }

    for (letter, ty, feature, map, op, w) in [
        ("b", Ty::I8, "SSE4_1", M3A, 0x20, W0),
        ("w", Ty::I16, "SSE2", M0F, 0xc4, W0),
        ("d", Ty::I32, "SSE4_1", M3A, 0x22, W0),
        ("q", Ty::I64, "SSE4_1", M3A, 0x22, W1),
    ] {
        let wide = match ty {
            Ty::I8 | Ty::I16 => "AVX512BW",
            _ => "AVX512DQ",
        };

        r.add(
            format!("pinsr{letter}"),
            VOp::Pinsr(ty),
            sse(feature, true, (P66, map, op)).wide(wide, w).w(w).imm(),
        );
    }

    for (letter, ty, feature, op, w) in [
        ("b", Ty::I8, "SSE4_1", 0x14, W0),
        ("w", Ty::I16, "SSE2", 0x15, W0),
        ("d", Ty::I32, "SSE4_1", 0x16, W0),
        ("q", Ty::I64, "SSE4_1", 0x16, W1),
    ] {
        let wide = match ty {
            Ty::I8 | Ty::I16 => "AVX512BW",
            _ => "AVX512DQ",
        };

        r.add(
            format!("pextr{letter}"),
            VOp::Pextr(ty),
            sse(feature, true, (P66, M3A, op))
                .wide(wide, w)
                .w(w)
                .lay(Mr)
                .imm(),
        );
    }

    r.add(
        "insertps",
        VOp::Insertps,
        sse("SSE4_1", false, (P66, M3A, 0x21))
            .wide("AVX512F", W0)
            .imm(),
    );
    r.add(
        "extractps",
        VOp::Extractps,
        sse("SSE4_1", false, (P66, M3A, 0x17))
            .wide("AVX512F", W0)
            .lay(Mr)
            .imm(),
    );
}
