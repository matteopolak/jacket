//! Carry-less multiply, AES, GFNI and SHA.
use super::super::row::Map::{M3A, M38};
use super::super::row::Pp::{Np, P66};
use super::super::row::W::{W0, W1};
use super::super::sem::{AesOp, GfOp, ShaOp, VOp};
use super::super::system::ExtOp;
use super::{Code, Rows, code, legacy, vex};

pub(super) fn crypto(r: &mut Rows) {
    // The VEX and EVEX forms need the same feature; 512 bits also needs the vector one.
    let same = |feature: &'static str, wide: &'static str, code: Code| {
        legacy(feature, code)
            .then(vex(feature, code))
            .wide(wide, W0)
    };

    for (name, imm) in [
        ("pclmulqdq", None),
        ("pclmullqlqdq", Some(0x00)),
        ("pclmulhqlqdq", Some(0x01)),
        ("pclmullqhqdq", Some(0x10)),
        ("pclmulhqhqdq", Some(0x11)),
    ] {
        let set = same("PCLMULQDQ", "VPCLMULQDQ", code(ExtOp::Pclmulqdq(0).enc()));

        r.add(name, VOp::Pclmul(imm), set.imm());
    }

    for (name, aes, op) in [
        ("aesenc", AesOp::Enc, ExtOp::Aesenc.enc().op),
        ("aesenclast", AesOp::EncLast, ExtOp::Aesenclast.enc().op),
        ("aesdec", AesOp::Dec, ExtOp::Aesdec.enc().op),
        ("aesdeclast", AesOp::DecLast, ExtOp::Aesdeclast.enc().op),
    ] {
        r.add(name, VOp::Aes(aes), same("AES", "VAES", (P66, M38, op)));
    }

    r.add(
        "aesimc",
        VOp::Aes(AesOp::Imc),
        legacy("AES", code(ExtOp::Aesimc.enc())).then(vex("AES", code(ExtOp::Aesimc.enc()))),
    );
    r.add(
        "aeskeygenassist",
        VOp::Aes(AesOp::KeygenAssist),
        legacy("AES", code(ExtOp::Aeskeygenassist(0).enc()))
            .then(vex("AES", code(ExtOp::Aeskeygenassist(0).enc())))
            .imm(),
    );

    r.add(
        "gf2p8mulb",
        VOp::Gf(GfOp::Mul),
        same("GFNI", "GFNI", (P66, M38, 0xcf)),
    );

    for (name, invert, op) in [
        ("gf2p8affineqb", false, 0xce),
        ("gf2p8affineinvqb", true, 0xcf),
    ] {
        let set = legacy("GFNI", (P66, M3A, op))
            .then(vex("GFNI", (P66, M3A, op)).w(W1))
            .wide("GFNI", W1);

        r.add(name, VOp::Gf(GfOp::Affine(invert)), set.imm());
    }

    r.add(
        "sha1rnds4",
        VOp::Sha(ShaOp::Sha1Rnds4),
        legacy("SHA", (Np, M3A, 0xcc)).imm(),
    );

    for (name, sha, op) in [
        ("sha1nexte", ShaOp::Sha1Nexte, 0xc8),
        ("sha1msg1", ShaOp::Sha1Msg1, 0xc9),
        ("sha1msg2", ShaOp::Sha1Msg2, 0xca),
        ("sha256rnds2", ShaOp::Sha256Rnds2, 0xcb),
        ("sha256msg1", ShaOp::Sha256Msg1, 0xcc),
        ("sha256msg2", ShaOp::Sha256Msg2, 0xcd),
    ] {
        r.add(name, VOp::Sha(sha), legacy("SHA", (Np, M38, op)));
    }
}
