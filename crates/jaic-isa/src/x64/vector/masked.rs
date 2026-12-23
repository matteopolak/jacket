//! Op-mask moves, masked loads and stores, gathers and scatters.
use super::super::row::Layout::{Mr, Vsib};
use super::super::row::Map::{M3A, M38};
use super::super::row::Pp::{F3, P66};
use super::super::row::W::{W0, W1};
use super::super::sem::{Ty, U1, VOp};
use super::{LANES, Rows, byte_word, evex, lane_w, vex};

/// Instructions about op-masks, and masked loads and stores.
pub(super) fn masked(r: &mut Rows) {
    for (ty, letter) in LANES {
        let small = matches!(ty, Ty::I8 | Ty::I16);
        let w = if matches!(ty, Ty::I16 | Ty::I64) {
            W1
        } else {
            W0
        };
        let by_dword = |op: u8| {
            if small {
                op
            } else {
                op + 1
            }
        };

        // Compare into a mask, with the predicate in an immediate.
        for (stem, unsigned, op) in [("pcmp", false, 0x3f), ("pcmpu", true, 0x3e)] {
            let code = (
                P66,
                M3A,
                if small {
                    op
                } else {
                    op - 0x20
                },
            );

            r.add(
                format!("{stem}{letter}"),
                VOp::IntCmp(ty, unsigned, None),
                evex(byte_word(ty, "AVX512BW", "AVX512F"), code).w(w).imm(),
            );
        }

        for (stem, inverted, pp) in [("ptestm", false, P66), ("ptestnm", true, F3)] {
            r.add(
                format!("{stem}{letter}"),
                VOp::Testm(ty, inverted),
                evex(
                    byte_word(ty, "AVX512BW", "AVX512F"),
                    (pp, M38, by_dword(0x26)),
                )
                .w(w),
            );
        }

        let mask_feature = byte_word(ty, "AVX512BW", "AVX512DQ");

        r.add(
            format!("pmovm2{letter}"),
            VOp::MaskToVec(ty),
            evex(
                mask_feature,
                (
                    F3,
                    M38,
                    if small {
                        0x28
                    } else {
                        0x38
                    },
                ),
            )
            .w(w),
        );
        r.add(
            format!("pmov{letter}2m"),
            VOp::VecToMask(ty),
            evex(
                mask_feature,
                (
                    F3,
                    M38,
                    if small {
                        0x29
                    } else {
                        0x39
                    },
                ),
            )
            .w(w),
        );

        let squeeze = byte_word(ty, "AVX512_VBMI2", "AVX512F");

        r.add(
            format!("pcompress{letter}"),
            VOp::Compress(ty),
            evex(
                squeeze,
                (
                    P66,
                    M38,
                    if small {
                        0x63
                    } else {
                        0x8b
                    },
                ),
            )
            .w(w)
            .lay(Mr),
        );
        r.add(
            format!("pexpand{letter}"),
            VOp::Expand(ty),
            evex(
                squeeze,
                (
                    P66,
                    M38,
                    if small {
                        0x62
                    } else {
                        0x89
                    },
                ),
            )
            .w(w),
        );

        let counts = byte_word(ty, "AVX512_BITALG", "AVX512_VPOPCNTDQ");

        r.add(
            format!("popcnt{letter}"),
            VOp::Unary(U1::Popcnt, ty, false),
            evex(
                counts,
                (
                    P66,
                    M38,
                    if small {
                        0x54
                    } else {
                        0x55
                    },
                ),
            )
            .w(w),
        );

        for (stem, unary, op) in [
            ("plzcnt", U1::Lzcnt, 0x44),
            ("pconflict", U1::Conflict, 0xc4),
        ] {
            let name = format!("{stem}{letter}");
            let set = evex("AVX512CD", (P66, M38, op)).w(lane_w(ty));

            if small {
                r.missing(name, VOp::Unary(unary, ty, false), set);
            } else {
                r.add(name, VOp::Unary(unary, ty, false), set);
            }
        }
    }

    for (suffix, ty, w) in [("ps", Ty::I32, W0), ("pd", Ty::I64, W1)] {
        r.add(
            format!("compress{suffix}"),
            VOp::Compress(ty),
            evex("AVX512F", (P66, M38, 0x8a)).w(w).lay(Mr),
        );
        r.add(
            format!("expand{suffix}"),
            VOp::Expand(ty),
            evex("AVX512F", (P66, M38, 0x88)).w(w),
        );
    }

    for (name, ty, feature, op, w) in [
        ("pmaskmovd", Ty::I32, "AVX2", 0x8c, W0),
        ("pmaskmovq", Ty::I64, "AVX2", 0x8c, W1),
        ("maskmovps", Ty::I32, "AVX", 0x2c, W0),
        ("maskmovpd", Ty::I64, "AVX", 0x2d, W0),
    ] {
        r.add(
            name,
            VOp::MaskMov(ty),
            vex(feature, (P66, M38, op)).w(w).store(op + 2),
        );
    }

    // (names, index bytes, element bytes, gather opcode, scatter opcode, W)
    for (int, float, index, element, gather, scatter, w) in [
        ("dd", "dps", 4, 4, (0x90, 0x92), (0xa0, 0xa2), W0),
        ("dq", "dpd", 4, 8, (0x90, 0x92), (0xa0, 0xa2), W1),
        ("qd", "qps", 8, 4, (0x91, 0x93), (0xa1, 0xa3), W0),
        ("qq", "qpd", 8, 8, (0x91, 0x93), (0xa1, 0xa3), W1),
    ] {
        for (name, op) in [
            (format!("pgather{int}"), gather.0),
            (format!("gather{float}"), gather.1),
        ] {
            r.add(
                name,
                VOp::Gather(index, element),
                vex("AVX2", (P66, M38, op))
                    .wide("AVX512F", w)
                    .w(w)
                    .lay(Vsib),
            );
        }

        for (name, op) in [
            (format!("pscatter{int}"), scatter.0),
            (format!("scatter{float}"), scatter.1),
        ] {
            r.add(
                name,
                VOp::Scatter(index, element),
                evex("AVX512F", (P66, M38, op)).w(w).lay(Vsib),
            );
        }
    }
}
