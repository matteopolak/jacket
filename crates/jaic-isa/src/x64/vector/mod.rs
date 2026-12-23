//! MMX, SSE, AVX and AVX-512 instructions. Encodings and features are from the Intel and AMD
//! manuals.
//!
//! A row is named without the `v` of the vector extensions. Its legacy encoding is the
//! unprefixed spelling (`paddd`), its VEX and EVEX encodings the `v` one (`vpaddd`).
mod convert;
mod crypto;
mod float;
mod integer;
mod masked;
mod moves;
mod shifts;
mod shuffles;

use super::row::Layout::{Missing, Mr};
use super::row::Pp::{F2, F3, Np, P66};
use super::row::Space::{Evex, Legacy, Vex};
use super::row::W::{W0, W1};
use super::row::{Enc, Layout, Map, Pp, Row, Space, W};
use super::sem::{Sem, Ty, VOp};

/// Prefix, map and opcode.
type Code = (Pp, Map, u8);

/// The encodings of one opcode.
#[derive(Clone)]
struct Set(Vec<Enc>);

fn one(space: Space, feature: &'static str, (pp, map, op): Code) -> Set {
    Set(vec![Enc::new(space, feature, pp, map, op)])
}

fn legacy(feature: &'static str, code: Code) -> Set {
    one(Legacy, feature, code)
}

fn vex(feature: &'static str, code: Code) -> Set {
    one(Vex, feature, code)
}

fn evex(feature: &'static str, code: Code) -> Set {
    one(Evex, feature, code)
}

/// An SSE instruction and its VEX form: `AVX2` for integer operations, `AVX` for floats.
fn sse(feature: &'static str, int: bool, code: Code) -> Set {
    legacy(feature, code).then(vex(
        if int {
            "AVX2"
        } else {
            "AVX"
        },
        code,
    ))
}

impl Set {
    fn then(mut self, other: Set) -> Set {
        self.0.extend(other.0);
        self
    }

    /// The same opcode under EVEX.
    fn wide(mut self, feature: &'static str, w: W) -> Set {
        let mut enc = self.0[self.0.len() - 1];

        enc.space = Evex;
        enc.feature = feature;
        enc.w = w;
        self.0.push(enc);
        self
    }

    fn each(mut self, f: impl Fn(&mut Enc)) -> Set {
        self.0.iter_mut().for_each(f);
        self
    }

    fn w(self, w: W) -> Set {
        self.each(|e| e.w = w)
    }

    fn ext(self, ext: u8) -> Set {
        self.each(|e| e.ext = ext)
    }

    fn lay(self, layout: Layout) -> Set {
        self.each(|e| e.layout = layout)
    }

    fn imm(self) -> Set {
        self.each(|e| e.imm = 1)
    }

    /// Follows with the store opcode: the same forms with the operands swapped.
    fn store(self, op: u8) -> Set {
        let mut stores = self.clone();

        for e in &mut stores.0 {
            e.op = op;
            e.layout = Mr;
        }

        self.then(stores)
    }
}

struct Rows<'a>(&'a mut Vec<Row>);

impl Rows<'_> {
    fn add(&mut self, name: impl Into<std::borrow::Cow<'static, str>>, op: VOp, set: Set) {
        self.0.push(Row {
            name: name.into(),
            sem: Sem::Vector(op),
            encs: set.0,
        });
    }

    /// A spelling the lowering takes that no processor has.
    fn missing(&mut self, name: impl Into<std::borrow::Cow<'static, str>>, op: VOp, set: Set) {
        self.add(name, op, set.lay(Missing));
    }
}

const LANES: [(Ty, &str); 4] = [
    (Ty::I8, "b"),
    (Ty::I16, "w"),
    (Ty::I32, "d"),
    (Ty::I64, "q"),
];

/// `ps`, `pd`, `ss` and `sd`: the suffix, lane type, whether scalar, and prefix.
const FLOATS: [(&str, Ty, bool, Pp); 4] = [
    ("ps", Ty::F32, false, Np),
    ("pd", Ty::F64, false, P66),
    ("ss", Ty::F32, true, F3),
    ("sd", Ty::F64, true, F2),
];

/// `W1` for qword and double lanes.
fn lane_w(ty: Ty) -> W {
    if matches!(ty, Ty::I64 | Ty::F64) {
        W1
    } else {
        W0
    }
}

fn byte_word(ty: Ty, small: &'static str, large: &'static str) -> &'static str {
    if matches!(ty, Ty::I8 | Ty::I16) {
        small
    } else {
        large
    }
}

fn precision(ty: Ty) -> &'static str {
    if ty == Ty::F32 {
        "SSE"
    } else {
        "SSE2"
    }
}

pub(super) fn rows(out: &mut Vec<Row>) {
    let mut r = Rows(out);

    moves::moves(&mut r);
    moves::broadcasts(&mut r);
    float::float_math(&mut r);
    integer::integer_math(&mut r);
    shifts::shifts(&mut r);
    shuffles::shuffles(&mut r);
    shuffles::inserts(&mut r);
    convert::conversions(&mut r);
    masked::masked(&mut r);
    crypto::crypto(&mut r);
}
