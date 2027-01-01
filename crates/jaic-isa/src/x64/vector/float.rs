//! Floating-point arithmetic.
use super::super::float::{FArith, and_bits, compare, xor_bits};
use super::super::packed::{Packed, PackedImm};
use super::super::row::Map::{M0F, M3A, M38};
use super::super::row::Pp::{Np, P66};
use super::super::sem::{FmaKind, Lane, Ty, U1, VOp};
use super::{FLOATS, Rows, evex, lane_w, precision, sse, vex};
use crate::Prec;

pub(super) fn float_math(r: &mut Rows) {
    for (stem, lane, op) in [
        ("add", Some(Lane::FAdd), FArith::Add.opcode()),
        ("mul", Some(Lane::FMul), FArith::Mul.opcode()),
        ("sub", Some(Lane::FSub), FArith::Sub.opcode()),
        ("min", Some(Lane::FMin), Packed::Minps.enc().op),
        ("div", Some(Lane::FDiv), FArith::Div.opcode()),
        ("max", Some(Lane::FMax), Packed::Maxps.enc().op),
        ("sqrt", None, FArith::Sqrt.opcode()),
    ] {
        for (suffix, ty, scalar, pp) in FLOATS {
            let kind = match lane {
                Some(lane) => VOp::Lanes(lane, ty, scalar),
                None => VOp::Sqrt(ty, scalar),
            };

            r.add(
                format!("{stem}{suffix}"),
                kind,
                sse(precision(ty), false, (pp, M0F, op)).wide("AVX512F", lane_w(ty)),
            );
        }
    }

    for (stem, lane, op) in [
        ("and", Lane::And, and_bits(Prec::F32).op),
        ("andn", Lane::AndNot, 0x55),
        ("or", Lane::Or, 0x56),
        ("xor", Lane::Xor, xor_bits(Prec::F32).op),
    ] {
        for (suffix, ty, _, pp) in &FLOATS[..2] {
            r.add(
                format!("{stem}{suffix}"),
                VOp::Lanes(lane, Ty::I64, false),
                sse(precision(*ty), false, (*pp, M0F, op)).wide("AVX512DQ", lane_w(*ty)),
            );
        }
    }

    for (suffix, ty, scalar, pp) in FLOATS {
        r.add(
            format!("cmp{suffix}"),
            VOp::FCmp(ty, scalar),
            sse(precision(ty), false, (pp, M0F, PackedImm::Cmpps.enc().op))
                .wide("AVX512F", lane_w(ty))
                .imm(),
        );
    }

    for (name, ty, pp) in [
        ("comiss", Ty::F32, Np),
        ("comisd", Ty::F64, P66),
        ("ucomiss", Ty::F32, Np),
        ("ucomisd", Ty::F64, P66),
    ] {
        let op = if name.starts_with('u') {
            compare(Prec::F32).op
        } else {
            0x2f
        };

        r.add(
            name,
            VOp::Comis(ty),
            sse(precision(ty), false, (pp, M0F, op)).wide("AVX512F", lane_w(ty)),
        );
    }

    for (i, (suffix, ty, scalar, _)) in (0u8..).zip(FLOATS) {
        // `round` and the AVX-512 `rndscale` share the opcodes 08..0B: ps, pd, ss, sd.
        let code = (P66, M3A, 0x08 + i);

        r.add(
            format!("round{suffix}"),
            VOp::Round(ty, scalar),
            sse("SSE4_1", false, code).imm(),
        );
        r.add(
            format!("rndscale{suffix}"),
            VOp::Round(ty, scalar),
            evex("AVX512F", code).w(lane_w(ty)).imm(),
        );
    }

    reciprocals(r);
    fused(r);
}

fn reciprocals(r: &mut Rows) {
    for (stem, unary, plain, ap14) in [
        ("rcp", U1::Rcp, 0x53, 0x4c),
        ("rsqrt", U1::Rsqrt, 0x52, 0x4e),
    ] {
        for (suffix, ty, scalar, pp) in FLOATS {
            let low = u8::from(scalar);
            let kind = VOp::Unary(unary, ty, scalar);
            // There is no double-precision `rcp`, and the `sd` spelling is not taken.
            let set = sse(precision(ty), false, (pp, M0F, plain));

            if matches!(suffix, "ps" | "ss") {
                r.add(format!("{stem}{suffix}"), kind, set);
            }

            r.add(
                format!("{stem}14{suffix}"),
                kind,
                evex("AVX512F", (P66, M38, ap14 + low)).w(lane_w(ty)),
            );
        }
    }
}

/// `f[n]m{add,sub}{132,213,231}{ps,pd,ss,sd}` and `fm{addsub,subadd}{132,213,231}{ps,pd}`.
fn fused(r: &mut Rows) {
    for (order, base) in [(132, 0x90), (213, 0xa0), (231, 0xb0)] {
        for (stem, kind, op) in [
            ("fmaddsub", FmaKind::MaddSub, 6),
            ("fmsubadd", FmaKind::MsubAdd, 7),
            ("fmadd", FmaKind::Madd, 8),
            ("fmsub", FmaKind::Msub, 10),
            ("fnmadd", FmaKind::Nmadd, 12),
            ("fnmsub", FmaKind::Nmsub, 14),
        ] {
            for (suffix, ty, scalar, _) in FLOATS {
                if scalar && matches!(kind, FmaKind::MaddSub | FmaKind::MsubAdd) {
                    continue;
                }

                let code = (P66, M38, base + op + u8::from(scalar));

                r.add(
                    format!("{stem}{order}{suffix}"),
                    VOp::Fma(kind, order, ty, scalar),
                    vex("FMA", code).wide("AVX512F", lane_w(ty)).w(lane_w(ty)),
                );
            }
        }
    }
}
