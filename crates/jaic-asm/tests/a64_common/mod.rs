//! Shared by the arm64 encoder tests: a row is `method(args)`, spelled as `tools/generators/asm_fixtures_a64.py`
//! writes it, and `replay` makes the call on any emitter.
#![allow(dead_code, reason = "each test file uses part of this module")]
#![allow(clippy::too_many_lines, reason = "one arm per Emit method")]

use jaic_asm::a64::{
    AddSubOp, Barrier, BitmaskOp, Cond, Emit, Extend, FArith, Fpr, Gpr, LogicOp, Mem, Neon, Rint,
    ShiftOp, Size, Text, Width,
};
use jaic_asm::{Code, Label, Prec, Product};
use jaic_object::SymId;

/// Every `Emit` method the rows may call.
pub(crate) const METHODS: &[&str] = &[
    "mov_rr",
    "mov_imm",
    "load",
    "load_signed",
    "store",
    "ldp",
    "stp",
    "fload",
    "fstore",
    "add_sub_rr",
    "add_sub_rr_lsl",
    "add_sub_ri",
    "logic_rr",
    "logic_ri",
    "madd",
    "msub",
    "sdiv",
    "udiv",
    "umulh",
    "smulh",
    "shift_rr",
    "shift_ri",
    "ubfm",
    "sbfm",
    "extr",
    "clz",
    "rbit",
    "rev",
    "rev16",
    "csel",
    "cset",
    "b",
    "b_cond",
    "adr",
    "cbz",
    "cbnz",
    "tbz",
    "tbnz",
    "br",
    "blr",
    "bl_sym",
    "ret",
    "adrp_add_sym",
    "adrp_ldr_got",
    "sub_sp_patchable",
    "fmov_rr",
    "fmov_to_gpr",
    "fmov_from_gpr",
    "farith",
    "fsqrt",
    "fneg",
    "fabs",
    "frint",
    "fcmp",
    "fmadd",
    "fcsel",
    "fcvt",
    "scvtf",
    "ucvtf",
    "fcvtzs",
    "fcvtzu",
    "ldxr",
    "stxr",
    "ldaxr",
    "stlxr",
    "ldar",
    "stlr",
    "dmb",
    "yield_",
    "isb",
    "mrs_cntvct",
    "brk",
    "nop",
    "cnt_8b",
    "addv_8b",
    "neon",
    "neon_not",
    "neon_dup",
    "neon_dup_lane",
    "neon_umov_d",
    "neon_ins_d",
    "neon_tbl",
    "neon_sign_bytes",
];

const NEON: [Neon; 23] = [
    Neon::Add,
    Neon::Sub,
    Neon::Mul,
    Neon::SMin,
    Neon::UMin,
    Neon::SMax,
    Neon::UMax,
    Neon::CmEq,
    Neon::CmGt,
    Neon::CmGe,
    Neon::CmHi,
    Neon::CmHs,
    Neon::And,
    Neon::Orr,
    Neon::Eor,
    Neon::Bsl,
    Neon::Addp,
    Neon::FAdd,
    Neon::FSub,
    Neon::FMul,
    Neon::FCmEq,
    Neon::FCmGt,
    Neon::FCmGe,
];

const CONDS: [Cond; 16] = [
    Cond::Eq,
    Cond::Ne,
    Cond::Hs,
    Cond::Lo,
    Cond::Mi,
    Cond::Pl,
    Cond::Vs,
    Cond::Vc,
    Cond::Hi,
    Cond::Ls,
    Cond::Ge,
    Cond::Lt,
    Cond::Gt,
    Cond::Le,
    Cond::Al,
    Cond::Nv,
];

/// The operands of one call.
struct Args<'a> {
    call: &'a str,
    items: Vec<&'a str>,
    at: usize,
}

/// Splits `text` at the commas outside parentheses.
fn split_top(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut start = 0;

    for (i, ch) in text.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(text[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }

    if !text[start..].trim().is_empty() {
        parts.push(text[start..].trim());
    }

    parts
}

/// The method name of a call.
pub(crate) fn method_of(call: &str) -> &str {
    call.split('(').next().unwrap_or(call)
}

fn parse_int(text: &str) -> i64 {
    let (neg, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let v = match body.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16),
        None => body.parse::<u64>(),
    }
    .unwrap_or_else(|_| panic!("bad number {text:?}"));

    if neg {
        (v as i64).wrapping_neg()
    } else {
        v as i64
    }
}

impl<'a> Args<'a> {
    fn next(&mut self) -> &'a str {
        let item = self
            .items
            .get(self.at)
            .unwrap_or_else(|| panic!("{}: too few operands", self.call));

        self.at += 1;
        item
    }

    fn size(&mut self) -> Size {
        match self.next() {
            "W" => Size::W,
            "X" => Size::X,
            other => panic!("{}: size {other:?}", self.call),
        }
    }

    fn gpr(&mut self) -> Gpr {
        let s = self.next();

        match s {
            "sp" | "zr" => Gpr(31),
            _ => Gpr(s
                .strip_prefix('x')
                .and_then(|n| n.parse().ok())
                .unwrap_or_else(|| panic!("{}: register {s:?}", self.call))),
        }
    }

    fn fpr(&mut self) -> Fpr {
        let s = self.next();

        Fpr(s
            .strip_prefix('v')
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("{}: register {s:?}", self.call)))
    }

    fn width(&mut self) -> Width {
        match self.next() {
            "B1" => Width::B1,
            "B2" => Width::B2,
            "B4" => Width::B4,
            "B8" => Width::B8,
            "B16" => Width::B16,
            other => panic!("{}: width {other:?}", self.call),
        }
    }

    fn prec(&mut self) -> Prec {
        match self.next() {
            "F32" => Prec::F32,
            "F64" => Prec::F64,
            other => panic!("{}: precision {other:?}", self.call),
        }
    }

    fn cond(&mut self) -> Cond {
        let s = self.next();

        CONDS
            .iter()
            .copied()
            .find(|c| format!("{c:?}") == s)
            .unwrap_or_else(|| panic!("{}: condition {s:?}", self.call))
    }

    fn int(&mut self) -> i64 {
        parse_int(self.next())
    }

    fn boolean(&mut self) -> bool {
        self.next() == "true"
    }

    fn word(&mut self) -> &'a str {
        self.next()
    }

    fn sym(&mut self) -> SymId {
        let s = self.next();

        SymId(
            s.strip_prefix("sym")
                .and_then(|n| n.parse().ok())
                .unwrap_or_else(|| panic!("{}: symbol {s:?}", self.call)),
        )
    }

    fn delta(&mut self) -> i32 {
        let s = self.next();

        let Some(n) = s.strip_prefix('@') else {
            panic!("{}: label {s:?}", self.call)
        };

        parse_int(n.trim_start_matches('+')) as i32
    }

    fn mem(&mut self) -> Mem {
        let s = self.next();
        let open = s.find('(').expect("memory operand");
        let inner = split_top(&s[open + 1..s.len() - 1]);
        let reg = |t: &str| {
            if t == "sp" || t == "zr" {
                Gpr(31)
            } else {
                Gpr(t[1..].parse().expect("register"))
            }
        };

        match &s[..open] {
            "off" => Mem::Offset {
                base: reg(inner[0]),
                disp: parse_int(inner[1]) as i32,
            },
            "pre" => Mem::Pre {
                base: reg(inner[0]),
                disp: parse_int(inner[1]) as i32,
            },
            "post" => Mem::Post {
                base: reg(inner[0]),
                disp: parse_int(inner[1]) as i32,
            },
            "idx" => Mem::Indexed {
                base: reg(inner[0]),
                index: reg(inner[1]),
                extend: match inner[2] {
                    "Uxtw" => Extend::Uxtw,
                    "Lsl" => Extend::Lsl,
                    "Sxtw" => Extend::Sxtw,
                    "Sxtx" => Extend::Sxtx,
                    other => panic!("extend {other:?}"),
                },
                scaled: inner[3] == "true",
            },
            other => panic!("{}: memory operand {other:?}", self.call),
        }
    }

    /// `Add` or `Sub`, then whether it sets the flags.
    fn addsub(&mut self) -> AddSubOp {
        let add = self.next() == "Add";

        match (add, self.boolean()) {
            (true, false) => AddSubOp::Add,
            (true, true) => AddSubOp::Adds,
            (false, false) => AddSubOp::Sub,
            (false, true) => AddSubOp::Subs,
        }
    }

    fn shift_op(&mut self) -> ShiftOp {
        match self.next() {
            "Lsl" => ShiftOp::Lsl,
            "Lsr" => ShiftOp::Lsr,
            "Asr" => ShiftOp::Asr,
            _ => ShiftOp::Ror,
        }
    }
}

/// Emits `f` with a label `delta` bytes away, padded with `nop`s.
fn at_label<E: Emit>(e: &mut E, delta: i32, f: impl FnOnce(&mut E, Label)) {
    let label = e.label();

    if delta > 0 {
        f(e, label);

        for _ in 0..delta / 4 - 1 {
            e.nop();
        }

        e.bind(label);
    } else {
        e.bind(label);

        for _ in 0..(-delta) / 4 {
            e.nop();
        }

        f(e, label);
    }
}

/// Makes the call `call` on `e`.
pub(crate) fn replay<E: Emit>(e: &mut E, call: &str) {
    let open = call
        .find('(')
        .unwrap_or_else(|| panic!("{call:?} is not a call"));
    let name = &call[..open];
    let mut a = Args {
        call,
        items: split_top(&call[open + 1..call.len() - 1]),
        at: 0,
    };

    match name {
        "mov_rr" => {
            let (s, d, r) = (a.size(), a.gpr(), a.gpr());

            e.mov_rr(s, d, r);
        }
        "mov_imm" => {
            let (s, d, i) = (a.size(), a.gpr(), a.int() as u64);

            e.mov_imm(s, d, i);
        }
        "load" => {
            let (w, d, m) = (a.width(), a.gpr(), a.mem());

            e.load(w, d, &m);
        }
        "load_signed" => {
            let (w, t, d, m) = (a.width(), a.size(), a.gpr(), a.mem());

            e.load_signed(w, t, d, &m);
        }
        "store" => {
            let (w, d, m) = (a.width(), a.gpr(), a.mem());

            e.store(w, d, &m);
        }
        "ldp" => {
            let (s, x, y, m) = (a.size(), a.gpr(), a.gpr(), a.mem());

            e.ldp(s, x, y, &m);
        }
        "stp" => {
            let (s, x, y, m) = (a.size(), a.gpr(), a.gpr(), a.mem());

            e.stp(s, x, y, &m);
        }
        "fload" => {
            let (w, d, m) = (a.width(), a.fpr(), a.mem());

            e.fload(w, d, &m);
        }
        "fstore" => {
            let (w, d, m) = (a.width(), a.fpr(), a.mem());

            e.fstore(w, d, &m);
        }
        "add_sub_rr" => {
            let (o, s) = (a.addsub(), a.size());
            let (d, x, y) = (a.gpr(), a.gpr(), a.gpr());

            e.add_sub_rr(o, s, d, x, y);
        }
        "add_sub_rr_lsl" => {
            let (o, s) = (a.addsub(), a.size());
            let (d, x, y, sh) = (a.gpr(), a.gpr(), a.gpr(), a.int() as u8);

            e.add_sub_rr_lsl(o, s, d, x, y, sh);
        }
        "add_sub_ri" => {
            let (o, s) = (a.addsub(), a.size());
            let (d, x, i, sh) = (a.gpr(), a.gpr(), a.int() as u16, a.boolean());

            e.add_sub_ri(o, s, d, x, i, sh);
        }
        "logic_rr" => {
            let (o, s, d, x, y) = (a.word(), a.size(), a.gpr(), a.gpr(), a.gpr());

            e.logic_rr(logic(o), s, d, x, y);
        }
        "logic_ri" => {
            let (o, s, d, x, i) = (a.word(), a.size(), a.gpr(), a.gpr(), a.int() as u64);

            e.logic_ri(bitmask(o), s, d, x, i);
        }
        "madd" => {
            let (s, d, x, y, z) = (a.size(), a.gpr(), a.gpr(), a.gpr(), a.gpr());

            e.madd(s, d, x, y, z);
        }
        "msub" => {
            let (s, d, x, y, z) = (a.size(), a.gpr(), a.gpr(), a.gpr(), a.gpr());

            e.msub(s, d, x, y, z);
        }
        "sdiv" => {
            let (s, d, x, y) = (a.size(), a.gpr(), a.gpr(), a.gpr());

            e.sdiv(s, d, x, y);
        }
        "udiv" => {
            let (s, d, x, y) = (a.size(), a.gpr(), a.gpr(), a.gpr());

            e.udiv(s, d, x, y);
        }
        "umulh" => {
            let (d, x, y) = (a.gpr(), a.gpr(), a.gpr());

            e.umulh(d, x, y);
        }
        "smulh" => {
            let (d, x, y) = (a.gpr(), a.gpr(), a.gpr());

            e.smulh(d, x, y);
        }
        "shift_rr" => {
            let (o, s, d, x, y) = (a.shift_op(), a.size(), a.gpr(), a.gpr(), a.gpr());

            e.shift_rr(o, s, d, x, y);
        }
        "shift_ri" => {
            let (o, s, d, x, n) = (a.shift_op(), a.size(), a.gpr(), a.gpr(), a.int() as u8);

            e.shift_ri(o, s, d, x, n);
        }
        "ubfm" => {
            let (s, d, x, r, i) = (a.size(), a.gpr(), a.gpr(), a.int() as u8, a.int() as u8);

            e.ubfm(s, d, x, r, i);
        }
        "sbfm" => {
            let (s, d, x, r, i) = (a.size(), a.gpr(), a.gpr(), a.int() as u8, a.int() as u8);

            e.sbfm(s, d, x, r, i);
        }
        "extr" => {
            let (s, d, x, y, l) = (a.size(), a.gpr(), a.gpr(), a.gpr(), a.int() as u8);

            e.extr(s, d, x, y, l);
        }
        "clz" => {
            let (s, d, x) = (a.size(), a.gpr(), a.gpr());

            e.clz(s, d, x);
        }
        "rbit" => {
            let (s, d, x) = (a.size(), a.gpr(), a.gpr());

            e.rbit(s, d, x);
        }
        "rev" => {
            let (s, d, x) = (a.size(), a.gpr(), a.gpr());

            e.rev(s, d, x);
        }
        "rev16" => {
            let (s, d, x) = (a.size(), a.gpr(), a.gpr());

            e.rev16(s, d, x);
        }
        "csel" => {
            let (s, c, d, x, y) = (a.size(), a.cond(), a.gpr(), a.gpr(), a.gpr());

            e.csel(s, c, d, x, y);
        }
        "cset" => {
            let (s, c, d) = (a.size(), a.cond(), a.gpr());

            e.cset(s, c, d);
        }
        "b" => at_label(e, a.delta(), E::b),
        "b_cond" => {
            let c = a.cond();

            at_label(e, a.delta(), |e, l| e.b_cond(c, l));
        }
        "adr" => {
            let d = a.gpr();

            at_label(e, a.delta(), |e, l| e.adr(d, l));
        }
        "cbz" => {
            let (s, r) = (a.size(), a.gpr());

            at_label(e, a.delta(), |e, l| e.cbz(s, r, l));
        }
        "cbnz" => {
            let (s, r) = (a.size(), a.gpr());

            at_label(e, a.delta(), |e, l| e.cbnz(s, r, l));
        }
        "tbz" => {
            let (r, bit) = (a.gpr(), a.int() as u8);

            at_label(e, a.delta(), |e, l| e.tbz(r, bit, l));
        }
        "tbnz" => {
            let (r, bit) = (a.gpr(), a.int() as u8);

            at_label(e, a.delta(), |e, l| e.tbnz(r, bit, l));
        }
        "br" => {
            let r = a.gpr();

            e.br(r);
        }
        "blr" => {
            let r = a.gpr();

            e.blr(r);
        }
        "bl_sym" => {
            let s = a.sym();

            e.bl_sym(s);
        }
        "ret" => e.ret(),
        "adrp_add_sym" => {
            let (d, s, i) = (a.gpr(), a.sym(), a.int() as i32);

            e.adrp_add_sym(d, s, i);
        }
        "adrp_ldr_got" => {
            let (d, s) = (a.gpr(), a.sym());

            e.adrp_ldr_got(d, s);
        }
        "sub_sp_patchable" => {
            let size = a.int() as u32;
            let token = e.sub_sp_patchable();

            e.patch_frame(token, size);
        }
        "fmov_rr" => {
            let (p, d, x) = (a.prec(), a.fpr(), a.fpr());

            e.fmov_rr(p, d, x);
        }
        "fmov_to_gpr" => {
            let (p, d, x) = (a.prec(), a.gpr(), a.fpr());

            e.fmov_to_gpr(p, d, x);
        }
        "fmov_from_gpr" => {
            let (p, d, x) = (a.prec(), a.fpr(), a.gpr());

            e.fmov_from_gpr(p, d, x);
        }
        "farith" => {
            let o = match a.word() {
                "Add" => FArith::Add,
                "Sub" => FArith::Sub,
                "Mul" => FArith::Mul,
                "Div" => FArith::Div,
                "Max" => FArith::Max,
                _ => FArith::Min,
            };
            let (p, d, x, y) = (a.prec(), a.fpr(), a.fpr(), a.fpr());

            e.farith(o, p, d, x, y);
        }
        "fsqrt" => {
            let (p, d, x) = (a.prec(), a.fpr(), a.fpr());

            e.fsqrt(p, d, x);
        }
        "fneg" => {
            let (p, d, x) = (a.prec(), a.fpr(), a.fpr());

            e.fneg(p, d, x);
        }
        "fabs" => {
            let (p, d, x) = (a.prec(), a.fpr(), a.fpr());

            e.fabs(p, d, x);
        }
        "frint" => {
            let m = match a.word() {
                "N" => Rint::N,
                "M" => Rint::M,
                "P" => Rint::P,
                "Z" => Rint::Z,
                "A" => Rint::A,
                "X" => Rint::X,
                _ => Rint::I,
            };
            let (p, d, x) = (a.prec(), a.fpr(), a.fpr());

            e.frint(m, p, d, x);
        }
        "fcmp" => {
            let (p, x, y) = (a.prec(), a.fpr(), a.fpr());

            e.fcmp(p, x, y);
        }
        "fmadd" => {
            let (p, d, x, y, z) = (a.prec(), a.fpr(), a.fpr(), a.fpr(), a.fpr());

            e.fmadd(p, d, x, y, z);
        }
        "fcsel" => {
            let (p, c, d, x, y) = (a.prec(), a.cond(), a.fpr(), a.fpr(), a.fpr());

            e.fcsel(p, c, d, x, y);
        }
        "fcvt" => {
            let (p, d, x) = (a.prec(), a.fpr(), a.fpr());

            e.fcvt(p, d, x);
        }
        "scvtf" => {
            let (s, p, d, x) = (a.size(), a.prec(), a.fpr(), a.gpr());

            e.scvtf(s, p, d, x);
        }
        "ucvtf" => {
            let (s, p, d, x) = (a.size(), a.prec(), a.fpr(), a.gpr());

            e.ucvtf(s, p, d, x);
        }
        "fcvtzs" => {
            let (p, s, d, x) = (a.prec(), a.size(), a.gpr(), a.fpr());

            e.fcvtzs(p, s, d, x);
        }
        "fcvtzu" => {
            let (p, s, d, x) = (a.prec(), a.size(), a.gpr(), a.fpr());

            e.fcvtzu(p, s, d, x);
        }
        "ldxr" => {
            let (w, d, b) = (a.width(), a.gpr(), a.gpr());

            e.ldxr(w, d, b);
        }
        "ldaxr" => {
            let (w, d, b) = (a.width(), a.gpr(), a.gpr());

            e.ldaxr(w, d, b);
        }
        "ldar" => {
            let (w, d, b) = (a.width(), a.gpr(), a.gpr());

            e.ldar(w, d, b);
        }
        "stlr" => {
            let (w, d, b) = (a.width(), a.gpr(), a.gpr());

            e.stlr(w, d, b);
        }
        "stxr" => {
            let (w, st, d, b) = (a.width(), a.gpr(), a.gpr(), a.gpr());

            e.stxr(w, st, d, b);
        }
        "stlxr" => {
            let (w, st, d, b) = (a.width(), a.gpr(), a.gpr(), a.gpr());

            e.stlxr(w, st, d, b);
        }
        "dmb" => e.dmb(match a.word() {
            "Ish" => Barrier::Ish,
            "IshLd" => Barrier::IshLd,
            _ => Barrier::IshSt,
        }),
        "yield_" => e.yield_(),
        "isb" => e.isb(),
        "mrs_cntvct" => {
            let d = a.gpr();

            e.mrs_cntvct(d);
        }
        "brk" => {
            let i = a.int() as u16;

            e.brk(i);
        }
        "nop" => e.nop(),
        "cnt_8b" => {
            let (d, x) = (a.fpr(), a.fpr());

            e.cnt_8b(d, x);
        }
        "neon" => {
            let name = a.next();
            let op = *NEON
                .iter()
                .find(|op| format!("{op:?}") == name)
                .expect("a vector operation");
            let lane = a.int() as u8;
            let (d, x, y) = (a.fpr(), a.fpr(), a.fpr());

            e.neon(op, lane, d, x, y);
        }
        "neon_not" => {
            let (d, x) = (a.fpr(), a.fpr());

            e.neon_not(d, x);
        }
        "neon_dup" => {
            let lane = a.int() as u8;
            let d = a.fpr();

            e.neon_dup(lane, d, a.gpr());
        }
        "neon_dup_lane" => {
            let lane = a.int() as u8;
            let (d, x) = (a.fpr(), a.fpr());

            e.neon_dup_lane(lane, d, x);
        }
        "neon_umov_d" => {
            let d = a.gpr();
            let x = a.fpr();

            e.neon_umov_d(d, x, a.int() as u8);
        }
        "neon_ins_d" => {
            let d = a.fpr();
            let index = a.int() as u8;

            e.neon_ins_d(d, index, a.gpr());
        }
        "neon_tbl" => {
            let (d, t, i) = (a.fpr(), a.fpr(), a.fpr());

            e.neon_tbl(d, t, i);
        }
        "neon_sign_bytes" => {
            let (d, x) = (a.fpr(), a.fpr());

            e.neon_sign_bytes(d, x);
        }
        "addv_8b" => {
            let (d, x) = (a.fpr(), a.fpr());

            e.addv_8b(d, x);
        }
        other => panic!("{call}: unknown method {other:?}"),
    }
}

fn logic(name: &str) -> LogicOp {
    match name {
        "And" => LogicOp::And,
        "Orr" => LogicOp::Orr,
        "Eor" => LogicOp::Eor,
        "Ands" => LogicOp::Ands,
        "Bic" => LogicOp::Bic,
        "Orn" => LogicOp::Orn,
        "Eon" => LogicOp::Eon,
        "Bics" => LogicOp::Bics,
        other => panic!("logic operation {other:?}"),
    }
}

fn bitmask(name: &str) -> BitmaskOp {
    match name {
        "And" => BitmaskOp::And,
        "Orr" => BitmaskOp::Orr,
        "Eor" => BitmaskOp::Eor,
        "Ands" => BitmaskOp::Ands,
        other => panic!("bitmask operation {other:?}"),
    }
}

/// The bytes `jaic_asm::a64::Asm` writes for `call`.
pub(crate) fn encode(call: &str) -> Vec<u8> {
    let mut asm = jaic_asm::a64::Asm::default();

    replay(&mut asm, call);
    asm.resolve()
        .unwrap_or_else(|e| panic!("{call}: labels do not resolve: {e}"));

    match asm.product() {
        Product::Bytes {
            bytes, ..
        } => bytes.to_vec(),
        Product::Text(_) => unreachable!("Asm writes bytes"),
    }
}

/// What `Text` prints for `call`, one instruction or label per ` ; `, a tab as a space.
pub(crate) fn print(call: &str) -> String {
    let names = |s: SymId, out: &mut String| {
        use std::fmt::Write;

        let _ = write!(out, "sym{}", s.0);
    };
    let mut text = Text::new(&names, 0);

    replay(&mut text, call);
    let Product::Text(t) = text.product() else {
        unreachable!("Text prints text")
    };

    t.lines()
        .map(|l| l.trim_start_matches('\t').replace('\t', " "))
        .collect::<Vec<_>>()
        .join(" ; ")
}

/// The bytes of a hexadecimal string.
pub(crate) fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hexadecimal"))
        .collect()
}

/// The bytes as hexadecimal.
pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;

    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}
