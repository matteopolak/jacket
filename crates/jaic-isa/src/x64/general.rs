//! General-purpose instructions. Encodings are from the Intel and AMD manuals.
//!
//! An opcode here is the 16/32/64-bit one; [`Enc::byte`] says the 8-bit form is one below it.
use super::row::Layout::{M, Mr, O, Rmv, Str, Vm, Zo};
use super::row::Map::{M0F, M3A, M38, One};
use super::row::Pp::{F2, F3, Np, P66};
use super::row::Space::{Legacy, Vex};
use super::row::W::{W0, W1};
use super::row::{Enc, Map, Pp, Row};
use super::sem::{Alu, BitTest, Cond, Fence, Op, Rep, Sem, ShiftKind, StrOp, Ty, XOp};

const BASE: &str = "x86-64";

fn x(feature: &'static str, map: Map, op: u8) -> Enc {
    Enc::new(Legacy, feature, Np, map, op)
}

fn px(feature: &'static str, pp: Pp, map: Map, op: u8) -> Enc {
    Enc::new(Legacy, feature, pp, map, op)
}

fn vex(feature: &'static str, pp: Pp, map: Map, op: u8) -> Enc {
    Enc::new(Vex, feature, pp, map, op)
}

/// The operand size picks `REX.W`; `16` adds the `66` prefix.
fn row(name: &'static str, op: Op, encs: Vec<Enc>) -> Row {
    Row {
        name: name.into(),
        sem: Sem::Core(op),
        encs,
    }
}

fn scalar(name: &'static str, op: XOp, encs: Vec<Enc>) -> Row {
    Row {
        name: name.into(),
        sem: Sem::Scalar(op),
        encs,
    }
}

/// `add r/m, r`, `add r, r/m`, `add r/m, imm8` and `add r/m, imm`: `digit` picks the group.
fn alu(name: &'static str, alu: Alu, digit: u8) -> Row {
    let base = digit << 3;

    row(
        name,
        Op::Alu(alu),
        vec![
            x(BASE, One, base + 1).b().lay(Mr),
            x(BASE, One, base + 3).b(),
            x(BASE, One, 0x83).ext(digit).lay(M).imm(1),
            x(BASE, One, 0x81).b().ext(digit).lay(M).imm(4),
        ],
    )
}

/// The shifts and rotates: by one, by `cl` and by an immediate.
fn shifts(op: Op, name: &'static str, digit: u8) -> Row {
    row(
        name,
        op,
        vec![
            x(BASE, One, 0xd1).b().ext(digit).lay(M),
            x(BASE, One, 0xd3).b().ext(digit).lay(M),
            x(BASE, One, 0xc1).b().ext(digit).lay(M).imm(1),
        ],
    )
}

fn unary(name: &'static str, op: Op, opcode: u8, digit: u8) -> Row {
    row(name, op, vec![x(BASE, One, opcode).b().ext(digit).lay(M)])
}

fn zero(name: &'static str, op: Op, feature: &'static str, map: Map, opcode: u8) -> Row {
    row(name, op, vec![x(feature, map, opcode).lay(Zo)])
}

/// The condition codes: their hardware number and every spelling.
const CONDITIONS: [(Cond, u8, &[&str]); 16] = [
    (Cond::O, 0, &["o"]),
    (Cond::No, 1, &["no"]),
    (Cond::B, 2, &["b", "c", "nae"]),
    (Cond::Ae, 3, &["ae", "nb", "nc"]),
    (Cond::E, 4, &["e", "z"]),
    (Cond::Ne, 5, &["ne", "nz"]),
    (Cond::Be, 6, &["be", "na"]),
    (Cond::A, 7, &["a", "nbe"]),
    (Cond::S, 8, &["s"]),
    (Cond::Ns, 9, &["ns"]),
    (Cond::P, 10, &["p", "pe"]),
    (Cond::Np, 11, &["np", "po"]),
    (Cond::L, 12, &["l", "nge"]),
    (Cond::Ge, 13, &["ge", "nl"]),
    (Cond::Le, 14, &["le", "ng"]),
    (Cond::G, 15, &["g", "nle"]),
];

pub(super) fn rows(out: &mut Vec<Row>) {
    core(out);
    conditional(out);
    extended(out);
    strings(out);
}

fn core(out: &mut Vec<Row>) {
    out.extend([
        row(
            "mov",
            Op::Mov,
            vec![
                x(BASE, One, 0x89).b().lay(Mr),
                x(BASE, One, 0x8b).b(),
                x(BASE, One, 0xc7).b().ext(0).lay(M).imm(4),
                x(BASE, One, 0xb8).lay(O).imm(8),
            ],
        ),
        row("movnti", Op::Mov, vec![x("SSE2", M0F, 0xc3).lay(Mr)]),
        row(
            "movbe",
            Op::Movbe,
            vec![x("MOVBE", M38, 0xf0), x("MOVBE", M38, 0xf1).lay(Mr)],
        ),
        row(
            "movzx",
            Op::Movzx,
            vec![x(BASE, M0F, 0xb6), x(BASE, M0F, 0xb7)],
        ),
        row(
            "movsx",
            Op::Movsx,
            vec![x(BASE, M0F, 0xbe), x(BASE, M0F, 0xbf)],
        ),
        row("movsxd", Op::Movsx, vec![x(BASE, One, 0x63).w(W1)]),
        row("lea", Op::Lea, vec![x(BASE, One, 0x8d)]),
        row("xchg", Op::Xchg, vec![x(BASE, One, 0x87).b().lay(Mr)]),
        row("xadd", Op::Xadd, vec![x(BASE, M0F, 0xc1).b().lay(Mr)]),
        row("cmpxchg", Op::Cmpxchg, vec![x(BASE, M0F, 0xb1).b().lay(Mr)]),
        alu("add", Alu::Add, 0),
        alu("or", Alu::Or, 1),
        alu("adc", Alu::Adc, 2),
        alu("sbb", Alu::Sbb, 3),
        alu("and", Alu::And, 4),
        alu("sub", Alu::Sub, 5),
        alu("xor", Alu::Xor, 6),
        alu("cmp", Alu::Cmp, 7),
        row(
            "test",
            Op::Alu(Alu::Test),
            vec![
                x(BASE, One, 0x85).b().lay(Mr),
                x(BASE, One, 0xf7).b().ext(0).lay(M).imm(4),
            ],
        ),
        unary("inc", Op::Inc, 0xff, 0),
        unary("dec", Op::Dec, 0xff, 1),
        unary("not", Op::Not, 0xf7, 2),
        unary("neg", Op::Neg, 0xf7, 3),
        unary("mul", Op::Mul, 0xf7, 4),
        row(
            "imul",
            Op::Imul,
            vec![
                x(BASE, M0F, 0xaf),
                x(BASE, One, 0x6b).imm(1),
                x(BASE, One, 0x69).imm(4),
                x(BASE, One, 0xf7).b().ext(5).lay(M),
            ],
        ),
        shifts(Op::Shift(ShiftKind::Rol), "rol", 0),
        shifts(Op::Shift(ShiftKind::Ror), "ror", 1),
        shifts(Op::Shift(ShiftKind::Shl), "shl", 4),
        shifts(Op::Shift(ShiftKind::Shl), "sal", 4),
        shifts(Op::Shift(ShiftKind::Shr), "shr", 5),
        shifts(Op::Shift(ShiftKind::Sar), "sar", 7),
    ]);

    for (name, test, opcode, digit) in [
        ("bt", BitTest::Bt, 0xa3, 4),
        ("bts", BitTest::Bts, 0xab, 5),
        ("btr", BitTest::Btr, 0xb3, 6),
        ("btc", BitTest::Btc, 0xbb, 7),
    ] {
        out.push(row(
            name,
            Op::Bt(test),
            vec![
                x(BASE, M0F, opcode).lay(Mr),
                x(BASE, M0F, 0xba).ext(digit).lay(M).imm(1),
            ],
        ));
    }

    out.extend([
        row("bsf", Op::Bsf, vec![x(BASE, M0F, 0xbc)]),
        row("bsr", Op::Bsr, vec![x(BASE, M0F, 0xbd)]),
        row("popcnt", Op::Popcnt, vec![px("POPCNT", F3, M0F, 0xb8)]),
        row("tzcnt", Op::Tzcnt, vec![px("BMI1", F3, M0F, 0xbc)]),
        row("lzcnt", Op::Lzcnt, vec![px("LZCNT", F3, M0F, 0xbd)]),
        row("bswap", Op::Bswap, vec![x(BASE, M0F, 0xc8).lay(O)]),
        row(
            "blsr",
            Op::Blsr,
            vec![vex("BMI1", Np, M38, 0xf3).ext(1).lay(Vm)],
        ),
        row(
            "blsmsk",
            Op::Blsmsk,
            vec![vex("BMI1", Np, M38, 0xf3).ext(2).lay(Vm)],
        ),
        row(
            "blsi",
            Op::Blsi,
            vec![vex("BMI1", Np, M38, 0xf3).ext(3).lay(Vm)],
        ),
        zero("nop", Op::Nop, BASE, One, 0x90),
        row(
            "lfence",
            Op::Fence(Fence::Load),
            vec![x("SSE2", M0F, 0xae).ext(0xe8).lay(Zo)],
        ),
        row(
            "mfence",
            Op::Fence(Fence::Full),
            vec![x("SSE2", M0F, 0xae).ext(0xf0).lay(Zo)],
        ),
        row(
            "sfence",
            Op::Fence(Fence::Store),
            vec![x("SSE", M0F, 0xae).ext(0xf8).lay(Zo)],
        ),
        row("pause", Op::Pause, vec![px("SSE2", F3, One, 0x90).lay(Zo)]),
        zero("int3", Op::Int3, BASE, One, 0xcc),
        zero("clc", Op::SetCarry(Some(false)), BASE, One, 0xf8),
        zero("stc", Op::SetCarry(Some(true)), BASE, One, 0xf9),
        zero("cmc", Op::SetCarry(None), BASE, One, 0xf5),
        zero("rdtsc", Op::Rdtsc, "TSC", M0F, 0x31),
        row(
            "rdtscp",
            Op::Rdtscp,
            vec![x("RDTSCP", M0F, 0x01).ext(0xf9).lay(Zo)],
        ),
        row(
            "rdrand",
            Op::Rdrand,
            vec![x("RDRAND", M0F, 0xc7).ext(6).lay(M)],
        ),
        row(
            "rdseed",
            Op::Rdseed,
            vec![x("RDSEED", M0F, 0xc7).ext(7).lay(M)],
        ),
        zero("cpuid", Op::Cpuid, BASE, M0F, 0xa2),
        zero("syscall", Op::Syscall, "SYSCALL_SYSRET", M0F, 0x05),
    ]);
}

fn conditional(out: &mut Vec<Row>) {
    for (cond, code, spellings) in CONDITIONS {
        for spelling in spellings {
            out.push(Row {
                name: format!("set{spelling}").into(),
                sem: Sem::Core(Op::Setcc(cond)),
                encs: vec![x(BASE, M0F, 0x90 + code).ext(0).lay(M)],
            });
            out.push(Row {
                name: format!("cmov{spelling}").into(),
                sem: Sem::Core(Op::Cmovcc(cond)),
                encs: vec![x("CMOV", M0F, 0x40 + code)],
            });
        }
    }
}

fn extended(out: &mut Vec<Row>) {
    let group3 = |name, signed, digit| {
        scalar(
            name,
            XOp::Div(signed),
            vec![x(BASE, One, 0xf7).b().ext(digit).lay(M)],
        )
    };
    // `66` is the 16-bit operand size, `REX.W` the 64-bit one.
    let widen = |name, ty, opcode, pp, w| {
        scalar(
            name,
            XOp::WidenA(ty),
            vec![px(BASE, pp, One, opcode).w(w).lay(Zo)],
        )
    };
    let fill = |name, ty, pp, w| {
        scalar(
            name,
            XOp::SignFill(ty),
            vec![px(BASE, pp, One, 0x99).w(w).lay(Zo)],
        )
    };

    out.extend([
        group3("div", false, 6),
        group3("idiv", true, 7),
        widen("cbw", Ty::I16, 0x98, P66, W0),
        widen("cwde", Ty::I32, 0x98, Np, W0),
        widen("cdqe", Ty::I64, 0x98, Np, W1),
        fill("cwd", Ty::I16, P66, W0),
        fill("cdq", Ty::I32, Np, W0),
        fill("cqo", Ty::I64, Np, W1),
        scalar(
            "shld",
            XOp::DoubleShift(true),
            vec![
                x(BASE, M0F, 0xa4).lay(Mr).imm(1),
                x(BASE, M0F, 0xa5).lay(Mr),
            ],
        ),
        scalar(
            "shrd",
            XOp::DoubleShift(false),
            vec![
                x(BASE, M0F, 0xac).lay(Mr).imm(1),
                x(BASE, M0F, 0xad).lay(Mr),
            ],
        ),
    ]);

    for (name, left, digit) in [("rcl", true, 2), ("rcr", false, 3)] {
        out.push(scalar(
            name,
            XOp::RotateCarry(left),
            vec![
                x(BASE, One, 0xd1).b().ext(digit).lay(M),
                x(BASE, One, 0xd3).b().ext(digit).lay(M),
                x(BASE, One, 0xc1).b().ext(digit).lay(M).imm(1),
            ],
        ));
    }

    out.extend([
        scalar("mulx", XOp::Mulx, vec![vex("BMI2", F2, M38, 0xf6)]),
        scalar("adcx", XOp::AddCarry(true), vec![px("ADX", P66, M38, 0xf6)]),
        scalar("adox", XOp::AddCarry(false), vec![px("ADX", F3, M38, 0xf6)]),
        scalar("andn", XOp::Andn, vec![vex("BMI1", Np, M38, 0xf2)]),
        scalar(
            "bextr",
            XOp::Bextr,
            vec![vex("BMI1", Np, M38, 0xf7).lay(Rmv)],
        ),
        scalar("bzhi", XOp::Bzhi, vec![vex("BMI2", Np, M38, 0xf5).lay(Rmv)]),
        scalar("pdep", XOp::Pdep, vec![vex("BMI2", F2, M38, 0xf5)]),
        scalar("pext", XOp::Pext, vec![vex("BMI2", F3, M38, 0xf5)]),
        scalar(
            "shlx",
            XOp::ShiftX(ShiftKind::Shl),
            vec![vex("BMI2", P66, M38, 0xf7).lay(Rmv)],
        ),
        scalar(
            "shrx",
            XOp::ShiftX(ShiftKind::Shr),
            vec![vex("BMI2", F2, M38, 0xf7).lay(Rmv)],
        ),
        scalar(
            "sarx",
            XOp::ShiftX(ShiftKind::Sar),
            vec![vex("BMI2", F3, M38, 0xf7).lay(Rmv)],
        ),
        scalar("rorx", XOp::Rorx, vec![vex("BMI2", F2, M3A, 0xf0).imm(1)]),
    ]);

    for name in ["crc32", "crc32d", "crc32q"] {
        out.push(scalar(
            name,
            XOp::Crc32,
            vec![px("SSE4_2", F2, M38, 0xf1).b()],
        ));
    }

    out.extend([
        scalar("lahf", XOp::Lahf, vec![x("LAHF_SAHF", One, 0x9f).lay(Zo)]),
        scalar("sahf", XOp::Sahf, vec![x("LAHF_SAHF", One, 0x9e).lay(Zo)]),
        scalar("xlat", XOp::Xlat, vec![x(BASE, One, 0xd7).lay(Zo)]),
        scalar("xlatb", XOp::Xlat, vec![x(BASE, One, 0xd7).lay(Zo)]),
    ]);

    for (name, feature, pp, opcode, digit) in [
        ("prefetchnta", "SSE", Np, 0x18, 0),
        ("prefetcht0", "SSE", Np, 0x18, 1),
        ("prefetcht1", "SSE", Np, 0x18, 2),
        ("prefetcht2", "SSE", Np, 0x18, 3),
        ("prefetchw", "PREFETCHW", Np, 0x0d, 1),
        ("prefetchwt1", "PREFETCHWT1", Np, 0x0d, 2),
        ("clflush", "CLFLUSH", Np, 0xae, 7),
        ("clflushopt", "CLFLUSHOPT", P66, 0xae, 7),
        ("clwb", "CLWB", P66, 0xae, 6),
        ("cldemote", "CLDEMOTE", Np, 0x1c, 0),
    ] {
        out.push(scalar(
            name,
            XOp::Hint,
            vec![px(feature, pp, M0F, opcode).ext(digit).lay(M)],
        ));
    }

    out.extend([
        scalar(
            "cld",
            XOp::Direction(false),
            vec![x(BASE, One, 0xfc).lay(Zo)],
        ),
        scalar(
            "std",
            XOp::Direction(true),
            vec![x(BASE, One, 0xfd).lay(Zo)],
        ),
        scalar(
            "cmpxchg8b",
            XOp::CmpxchgPair(Ty::I32),
            vec![x("CX8", M0F, 0xc7).ext(1).lay(M)],
        ),
        scalar(
            "cmpxchg16b",
            XOp::CmpxchgPair(Ty::I64),
            vec![x("CMPXCHG16B", M0F, 0xc7).w(W1).ext(1).lay(M)],
        ),
        scalar("int", XOp::Int, vec![x(BASE, One, 0xcd).lay(Zo).imm(1)]),
        scalar(
            "xgetbv",
            XOp::Xgetbv,
            vec![x("XSAVE", M0F, 0x01).ext(0xd0).lay(Zo)],
        ),
        scalar(
            "stmxcsr",
            XOp::Stmxcsr,
            vec![x("SSE", M0F, 0xae).ext(3).lay(M)],
        ),
        scalar(
            "ldmxcsr",
            XOp::Ldmxcsr,
            vec![x("SSE", M0F, 0xae).ext(2).lay(M)],
        ),
        scalar(
            "rdpid",
            XOp::Rdpid,
            vec![px("RDPID", F3, M0F, 0xc7).ext(7).lay(M)],
        ),
    ]);
}

fn strings(out: &mut Vec<Row>) {
    let kinds: [(&str, StrOp, u8); 5] = [
        ("movs", StrOp::Movs, 0xa5),
        ("stos", StrOp::Stos, 0xab),
        ("lods", StrOp::Lods, 0xad),
        ("cmps", StrOp::Cmps, 0xa7),
        ("scas", StrOp::Scas, 0xaf),
    ];

    for (name, op, opcode) in kinds {
        // `rep` repeats moves, stores and loads; `repe`/`repne` compares and scans.
        let prefixes: &[(&str, Rep, Pp)] = if matches!(op, StrOp::Cmps | StrOp::Scas) {
            &[
                ("", Rep::Once, Np),
                ("repe_", Rep::Repe, F3),
                ("repz_", Rep::Repe, F3),
                ("repne_", Rep::Repne, F2),
                ("repnz_", Rep::Repne, F2),
            ]
        } else {
            &[("", Rep::Once, Np), ("rep_", Rep::Count, F3)]
        };

        for &(prefix, rep, pp) in prefixes {
            out.push(Row {
                name: format!("{prefix}{name}").into(),
                sem: Sem::Scalar(XOp::Str(op, rep)),
                encs: vec![px(BASE, pp, One, opcode).b().lay(Str)],
            });
        }
    }
}
