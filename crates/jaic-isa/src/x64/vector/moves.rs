//! Moves, broadcasts and mask-register independent loads and stores.
use super::super::float::{
    MOVAPS, MOVD_FROM_GPR, MOVD_TO_GPR, MOVDQU_MR, MOVDQU_RM, PMOVMSKB, load_scalar, store_scalar,
};
use super::super::packed::Packed;
use super::super::row::Layout::{Mr, Zo};
use super::super::row::Map::{M0F, M38};
use super::super::row::Pp::{F2, F3, Np, P66};
use super::super::row::W::{W0, W1};
use super::super::sem::{DupKind, Ty, VOp};
use super::{Rows, code, evex, lane_w, legacy, precision, sse, vex};
use crate::Prec;

pub(super) fn moves(r: &mut Rows) {
    for (name, feature, int, pp, load, store) in [
        ("movups", "SSE", false, Np, 0x10, 0x11),
        ("movupd", "SSE2", false, P66, 0x10, 0x11),
        ("movaps", "SSE", false, MOVAPS.pp, MOVAPS.op, 0x29),
        ("movapd", "SSE2", false, P66, 0x28, 0x29),
        ("movdqa", "SSE2", true, P66, Packed::Movdqa.enc().op, 0x7f),
        (
            "movdqu",
            "SSE2",
            true,
            MOVDQU_RM.pp,
            MOVDQU_RM.op,
            MOVDQU_MR.op,
        ),
    ] {
        // `vmovdqa` of a zmm register assembles as the qword form.
        let w = if matches!(name, "movupd" | "movapd" | "movdqa" | "movdqu") {
            W1
        } else {
            W0
        };

        r.add(
            name,
            VOp::Move,
            sse(feature, int, (pp, M0F, load))
                .wide("AVX512F", w)
                .store(store),
        );
    }

    for (name, feature, pp, w) in [
        ("movdqa32", "AVX512F", P66, W0),
        ("movdqa64", "AVX512F", P66, W1),
        ("movdqu32", "AVX512F", F3, W0),
        ("movdqu64", "AVX512F", F3, W1),
        ("movdqu8", "AVX512BW", F2, W0),
        ("movdqu16", "AVX512BW", F2, W1),
    ] {
        r.add(
            name,
            VOp::Move,
            evex(feature, (pp, M0F, 0x6f)).w(w).store(0x7f),
        );
    }

    r.add("lddqu", VOp::Move, sse("SSE3", true, (F2, M0F, 0xf0)));
    r.add(
        "movntdq",
        VOp::Move,
        sse("SSE2", true, (P66, M0F, 0xe7))
            .wide("AVX512F", W0)
            .lay(Mr),
    );
    r.add(
        "movntps",
        VOp::Move,
        sse("SSE", false, (Np, M0F, 0x2b))
            .wide("AVX512F", W0)
            .lay(Mr),
    );
    r.add(
        "movntpd",
        VOp::Move,
        sse("SSE2", false, (P66, M0F, 0x2b))
            .wide("AVX512F", W1)
            .lay(Mr),
    );
    r.add(
        "movntdqa",
        VOp::Move,
        sse("SSE4_1", true, (P66, M38, 0x2a)).wide("AVX512F", W0),
    );
    r.add(
        "movd",
        VOp::MovScalarInt(4),
        sse("SSE2", false, code(MOVD_FROM_GPR))
            .wide("AVX512F", W0)
            .store(MOVD_TO_GPR.op),
    );
    r.add(
        "movq",
        VOp::MovScalarInt(8),
        sse("SSE2", false, code(MOVD_FROM_GPR))
            .wide("AVX512F", W1)
            .w(W1)
            .store(MOVD_TO_GPR.op)
            .then(sse("SSE2", false, (F3, M0F, 0x7e)).wide("AVX512F", W1))
            .then(
                sse("SSE2", false, (P66, M0F, 0xd6))
                    .wide("AVX512F", W1)
                    .lay(Mr),
            ),
    );

    for (name, ty, p) in [("movss", Ty::F32, Prec::F32), ("movsd", Ty::F64, Prec::F64)] {
        r.add(
            name,
            VOp::MovScalarFloat(ty),
            sse(precision(ty), false, code(load_scalar(p)))
                .wide("AVX512F", lane_w(ty))
                .store(store_scalar(p).op),
        );
    }

    for (name, high, pp) in [
        ("movhps", true, Np),
        ("movhpd", true, P66),
        ("movlps", false, Np),
        ("movlpd", false, P66),
    ] {
        let load = if high {
            0x16
        } else {
            0x12
        };
        let (feature, w) = if pp == P66 {
            ("SSE2", W1)
        } else {
            ("SSE", W0)
        };

        r.add(
            name,
            VOp::MovHalf(high),
            sse(feature, false, (pp, M0F, load))
                .wide("AVX512F", w)
                .store(load + 1),
        );
    }

    r.add(
        "movhlps",
        VOp::Movhlps,
        sse("SSE", false, (Np, M0F, 0x12)).wide("AVX512F", W0),
    );
    r.add(
        "movlhps",
        VOp::Movlhps,
        sse("SSE", false, (Np, M0F, 0x16)).wide("AVX512F", W0),
    );

    for (name, kind, pp, op, w) in [
        ("movddup", DupKind::Low64, F2, 0x12, W1),
        ("movshdup", DupKind::OddF32, F3, 0x16, W0),
        ("movsldup", DupKind::EvenF32, F3, 0x12, W0),
    ] {
        r.add(
            name,
            VOp::Dup(kind),
            sse("SSE3", false, (pp, M0F, op)).wide("AVX512F", w),
        );
    }

    r.add(
        "movmskps",
        VOp::Movmsk(4),
        sse("SSE", false, (Np, M0F, 0x50)),
    );
    r.add(
        "movmskpd",
        VOp::Movmsk(8),
        sse("SSE2", false, (P66, M0F, 0x50)),
    );
    r.add(
        "pmovmskb",
        VOp::Movmsk(1),
        sse("SSE2", true, code(PMOVMSKB)),
    );

    r.add("emms", VOp::Nop, legacy("MMX", (Np, M0F, 0x77)).lay(Zo));
    r.add("zeroupper", VOp::Nop, vex("AVX", (Np, M0F, 0x77)).lay(Zo));
    r.add(
        "zeroall",
        VOp::Nop,
        vex("AVX", (Np, M0F, 0x77)).lay(Zo).each(|e| e.l1 = true),
    );
}

pub(super) fn broadcasts(r: &mut Rows) {
    r.add(
        "broadcastss",
        VOp::Broadcast(4),
        vex("AVX", (P66, M38, 0x18)).wide("AVX512F", W0),
    );
    r.add(
        "broadcastsd",
        VOp::Broadcast(8),
        vex("AVX", (P66, M38, 0x19)).wide("AVX512F", W1),
    );
    r.add(
        "broadcastf128",
        VOp::Broadcast(16),
        vex("AVX", (P66, M38, 0x1a)),
    );
    r.add(
        "broadcasti128",
        VOp::Broadcast(16),
        vex("AVX2", (P66, M38, 0x5a)),
    );

    // The source is a vector register or memory, or (0x7a..0x7c) a general register.
    for (name, bytes, op, gpr, w) in [
        ("pbroadcastb", 1, 0x78, 0x7a, W0),
        ("pbroadcastw", 2, 0x79, 0x7b, W0),
        ("pbroadcastd", 4, 0x58, 0x7c, W0),
        ("pbroadcastq", 8, 0x59, 0x7c, W1),
    ] {
        let wide = if bytes < 4 {
            "AVX512BW"
        } else {
            "AVX512F"
        };

        r.add(
            name,
            VOp::Broadcast(bytes),
            vex("AVX2", (P66, M38, op))
                .wide(wide, w)
                .then(evex(wide, (P66, M38, gpr)).w(w)),
        );
    }

    for (name, bytes, feature, op, w) in [
        ("broadcasti32x2", 8, "AVX512DQ", 0x59, W0),
        ("broadcastf32x2", 8, "AVX512DQ", 0x19, W0),
        ("broadcasti32x4", 16, "AVX512F", 0x5a, W0),
        ("broadcasti64x2", 16, "AVX512DQ", 0x5a, W1),
        ("broadcastf32x4", 16, "AVX512F", 0x1a, W0),
        ("broadcastf64x2", 16, "AVX512DQ", 0x1a, W1),
        ("broadcasti32x8", 32, "AVX512DQ", 0x5b, W0),
        ("broadcasti64x4", 32, "AVX512F", 0x5b, W1),
        ("broadcastf32x8", 32, "AVX512DQ", 0x1b, W0),
        ("broadcastf64x4", 32, "AVX512F", 0x1b, W1),
    ] {
        r.add(
            name,
            VOp::Broadcast(bytes),
            evex(feature, (P66, M38, op)).w(w),
        );
    }

    for (name, ty, w) in [
        ("pbroadcastmb2q", Ty::I64, (0x2a, W1)),
        ("pbroadcastmw2d", Ty::I32, (0x3a, W0)),
    ] {
        r.add(
            name,
            VOp::BroadcastMask(ty),
            evex("AVX512CD", (F3, M38, w.0)).w(w.1),
        );
    }
}
