//! Conversions, widening, narrowing and packing.
use super::super::float::{convert as convert_scalar, float_to_int, int_to_float};
use super::super::packed::Packed;
use super::super::row::Layout::Mr;
use super::super::row::Map::{M0F, M3A, M38};
use super::super::row::Pp;
use super::super::row::Pp::{F2, F3, Np, P66};
use super::super::row::W::{W0, W1};
use super::super::sem::{Conv, Cvt, Sat, Ty, VOp};
use super::{Rows, code, evex, precision, sse, vex};
use crate::Prec;

/// The scalar float operands, with their mandatory prefix.
const SCALARS: [(&str, Ty, Pp, Prec); 2] = [
    ("ss", Ty::F32, F3, Prec::F32),
    ("sd", Ty::F64, F2, Prec::F64),
];

pub(super) fn conversions(r: &mut Rows) {
    // The packed dword conversions of the core set.
    for (name, cvt, pp) in [
        ("cvtdq2ps", Cvt::IntToFloat, Np),
        ("cvtps2dq", Cvt::FloatToInt, P66),
        ("cvttps2dq", Cvt::FloatToIntTrunc, F3),
    ] {
        r.add(
            name,
            VOp::CvtDq(cvt),
            sse("SSE2", false, (pp, M0F, 0x5b)).wide("AVX512F", W0),
        );
    }

    let to_float = |to, unsigned| Conv::IntToFloat(Ty::I32, to, unsigned);
    let q_to_float = |to, unsigned| Conv::IntToFloat(Ty::I64, to, unsigned);
    let to_int = |from, to, truncate, unsigned| Conv::FloatToInt(from, to, truncate, unsigned);

    r.add(
        "cvtdq2pd",
        VOp::Cvt(to_float(Ty::F64, false)),
        sse("SSE2", false, (F3, M0F, 0xe6)).wide("AVX512F", W0),
    );
    r.add(
        "cvtpd2dq",
        VOp::Cvt(to_int(Ty::F64, Ty::I32, false, false)),
        sse("SSE2", false, (F2, M0F, 0xe6)).wide("AVX512F", W1),
    );
    r.add(
        "cvttpd2dq",
        VOp::Cvt(to_int(Ty::F64, Ty::I32, true, false)),
        sse("SSE2", false, (P66, M0F, 0xe6)).wide("AVX512F", W1),
    );
    r.add(
        "cvtps2pd",
        VOp::Cvt(Conv::FloatToFloat(Ty::F32, Ty::F64)),
        sse("SSE2", false, (Np, M0F, 0x5a)).wide("AVX512F", W0),
    );
    r.add(
        "cvtpd2ps",
        VOp::Cvt(Conv::FloatToFloat(Ty::F64, Ty::F32)),
        sse("SSE2", false, (P66, M0F, 0x5a)).wide("AVX512F", W1),
    );
    r.add(
        "cvtss2sd",
        VOp::Cvt(Conv::ScalarFloat(Ty::F32, Ty::F64)),
        sse("SSE2", false, code(convert_scalar(Prec::F32))).wide("AVX512F", W0),
    );
    r.add(
        "cvtsd2ss",
        VOp::Cvt(Conv::ScalarFloat(Ty::F64, Ty::F32)),
        sse("SSE2", false, code(convert_scalar(Prec::F64))).wide("AVX512F", W1),
    );

    // AVX-512 only.
    for (name, conv, feature, pp, op, w) in [
        (
            "cvtudq2ps",
            to_float(Ty::F32, true),
            "AVX512F",
            F2,
            0x7a,
            W0,
        ),
        (
            "cvtudq2pd",
            to_float(Ty::F64, true),
            "AVX512F",
            F3,
            0x7a,
            W0,
        ),
        (
            "cvtqq2ps",
            q_to_float(Ty::F32, false),
            "AVX512DQ",
            Np,
            0x5b,
            W1,
        ),
        (
            "cvtqq2pd",
            q_to_float(Ty::F64, false),
            "AVX512DQ",
            F3,
            0xe6,
            W1,
        ),
        (
            "cvtuqq2ps",
            q_to_float(Ty::F32, true),
            "AVX512DQ",
            F2,
            0x7a,
            W1,
        ),
        (
            "cvtuqq2pd",
            q_to_float(Ty::F64, true),
            "AVX512DQ",
            F3,
            0x7a,
            W1,
        ),
        (
            "cvtps2udq",
            to_int(Ty::F32, Ty::I32, false, true),
            "AVX512F",
            Np,
            0x79,
            W0,
        ),
        (
            "cvttps2udq",
            to_int(Ty::F32, Ty::I32, true, true),
            "AVX512F",
            Np,
            0x78,
            W0,
        ),
        (
            "cvtpd2udq",
            to_int(Ty::F64, Ty::I32, false, true),
            "AVX512F",
            Np,
            0x79,
            W1,
        ),
        (
            "cvttpd2udq",
            to_int(Ty::F64, Ty::I32, true, true),
            "AVX512F",
            Np,
            0x78,
            W1,
        ),
        (
            "cvtps2qq",
            to_int(Ty::F32, Ty::I64, false, false),
            "AVX512DQ",
            P66,
            0x7b,
            W0,
        ),
        (
            "cvttps2qq",
            to_int(Ty::F32, Ty::I64, true, false),
            "AVX512DQ",
            P66,
            0x7a,
            W0,
        ),
        (
            "cvtpd2qq",
            to_int(Ty::F64, Ty::I64, false, false),
            "AVX512DQ",
            P66,
            0x7b,
            W1,
        ),
        (
            "cvttpd2qq",
            to_int(Ty::F64, Ty::I64, true, false),
            "AVX512DQ",
            P66,
            0x7a,
            W1,
        ),
        (
            "cvtps2uqq",
            to_int(Ty::F32, Ty::I64, false, true),
            "AVX512DQ",
            P66,
            0x79,
            W0,
        ),
        (
            "cvttps2uqq",
            to_int(Ty::F32, Ty::I64, true, true),
            "AVX512DQ",
            P66,
            0x78,
            W0,
        ),
        (
            "cvtpd2uqq",
            to_int(Ty::F64, Ty::I64, false, true),
            "AVX512DQ",
            P66,
            0x79,
            W1,
        ),
        (
            "cvttpd2uqq",
            to_int(Ty::F64, Ty::I64, true, true),
            "AVX512DQ",
            P66,
            0x78,
            W1,
        ),
    ] {
        r.add(name, VOp::Cvt(conv), evex(feature, (pp, M0F, op)).w(w));
    }

    for (suffix, ty, pp, p) in SCALARS {
        let feature = precision(ty);

        r.add(
            format!("cvtsi2{suffix}"),
            VOp::Cvt(Conv::GprToScalar(ty, false)),
            sse(feature, false, code(int_to_float(p))).wide("AVX512F", W0),
        );
        r.add(
            format!("cvtusi2{suffix}"),
            VOp::Cvt(Conv::GprToScalar(ty, true)),
            evex("AVX512F", (pp, M0F, 0x7b)),
        );

        for (stem, truncate, op) in [("cvt", false, 0x2d), ("cvtt", true, float_to_int(p).op)] {
            r.add(
                format!("{stem}{suffix}2si"),
                VOp::Cvt(Conv::ScalarToGpr(ty, truncate, false)),
                sse(feature, false, (pp, M0F, op)).wide("AVX512F", W0),
            );
            r.add(
                format!("{stem}{suffix}2usi"),
                VOp::Cvt(Conv::ScalarToGpr(ty, truncate, true)),
                evex(
                    "AVX512F",
                    (
                        pp,
                        M0F,
                        if truncate {
                            0x78
                        } else {
                            0x79
                        },
                    ),
                ),
            );
        }
    }

    r.add(
        "cvtph2ps",
        VOp::Half(false),
        vex("F16C", (P66, M38, 0x13)).wide("AVX512F", W0).w(W0),
    );
    r.add(
        "cvtps2ph",
        VOp::Half(true),
        vex("F16C", (P66, M3A, 0x1d))
            .wide("AVX512F", W0)
            .w(W0)
            .lay(Mr)
            .imm(),
    );

    widen_narrow(r);
}

fn widen_narrow(r: &mut Rows) {
    for (stem, signed, base) in [("pmovsx", true, 0x20), ("pmovzx", false, 0x30)] {
        for (pair, from, to, offset) in [
            ("bw", Ty::I8, Ty::I16, 0),
            ("bd", Ty::I8, Ty::I32, 1),
            ("bq", Ty::I8, Ty::I64, 2),
            ("wd", Ty::I16, Ty::I32, 3),
            ("wq", Ty::I16, Ty::I64, 4),
            ("dq", Ty::I32, Ty::I64, 5),
        ] {
            let wide = if to == Ty::I16 {
                "AVX512BW"
            } else {
                "AVX512F"
            };

            r.add(
                format!("{stem}{pair}"),
                VOp::Extend(from, to, signed),
                sse("SSE4_1", true, (P66, M38, base + offset)).wide(wide, W0),
            );
        }
    }

    for (stem, sat, base) in [
        ("pmov", Sat::Wrap, 0x30),
        ("pmovs", Sat::Signed, 0x20),
        ("pmovus", Sat::Unsigned, 0x10),
    ] {
        for (pair, from, to, offset) in [
            ("wb", Ty::I16, Ty::I8, 0),
            ("db", Ty::I32, Ty::I8, 1),
            ("qb", Ty::I64, Ty::I8, 2),
            ("dw", Ty::I32, Ty::I16, 3),
            ("qw", Ty::I64, Ty::I16, 4),
            ("qd", Ty::I64, Ty::I32, 5),
        ] {
            let feature = if from == Ty::I16 {
                "AVX512BW"
            } else {
                "AVX512F"
            };

            r.add(
                format!("{stem}{pair}"),
                VOp::Narrow(from, to, sat),
                evex(feature, (F3, M38, base + offset)).w(W0).lay(Mr),
            );
        }
    }

    for (name, from, unsigned, feature, map, op) in [
        ("packsswb", Ty::I16, false, "SSE2", M0F, 0x63),
        ("packssdw", Ty::I32, false, "SSE2", M0F, 0x6b),
        (
            "packuswb",
            Ty::I16,
            true,
            "SSE2",
            M0F,
            Packed::Packuswb.enc().op,
        ),
        ("packusdw", Ty::I32, true, "SSE4_1", M38, 0x2b),
    ] {
        r.add(
            name,
            VOp::Pack(from, unsigned),
            sse(feature, true, (P66, map, op)).wide("AVX512BW", W0),
        );
    }
}
