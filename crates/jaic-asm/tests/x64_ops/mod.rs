//! Ours: the textual form of one `x64::Emit` call (`mov_rr(B4, r3, r9)`), shared by the fixture
//! replay and the random sweep: [`run`] parses a call and makes it on any emitter.
#![allow(dead_code, reason = "each test file uses a part of this module")]

use jaic_asm::Prec;
use jaic_asm::x64::{
    Alu, Base, Cond, Emit, ExtOp, FArith, Fence, Gpr, Mem, Packed, PackedImm, PackedShift,
    Prefetch, Scale, Shift, Size, UnaryOp, Xmm,
};
use jaic_object::{RelocKind, SymId};

fn gpr(s: &str) -> Gpr {
    Gpr(s
        .strip_prefix('r')
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("register {s}")))
}

fn xmm(s: &str) -> Xmm {
    Xmm(s
        .strip_prefix('x')
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("xmm {s}")))
}

fn sym(s: &str) -> SymId {
    SymId(
        s.strip_prefix('s')
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("symbol {s}")),
    )
}

fn size(s: &str) -> Size {
    match s {
        "B1" => Size::B1,
        "B2" => Size::B2,
        "B4" => Size::B4,
        "B8" => Size::B8,
        _ => panic!("size {s}"),
    }
}

fn prec(s: &str) -> Prec {
    match s {
        "F32" => Prec::F32,
        "F64" => Prec::F64,
        _ => panic!("precision {s}"),
    }
}

fn int(s: &str) -> i64 {
    s.parse().unwrap_or_else(|_| panic!("immediate {s}"))
}

fn imm(s: &str) -> i32 {
    i32::try_from(int(s)).unwrap_or_else(|_| panic!("immediate {s} is not 32 bits"))
}

fn alu(s: &str) -> Alu {
    match s {
        "Add" => Alu::Add,
        "Or" => Alu::Or,
        "Adc" => Alu::Adc,
        "Sbb" => Alu::Sbb,
        "And" => Alu::And,
        "Sub" => Alu::Sub,
        "Xor" => Alu::Xor,
        "Cmp" => Alu::Cmp,
        _ => panic!("alu {s}"),
    }
}

fn unary(s: &str) -> UnaryOp {
    UnaryOp::ALL
        .into_iter()
        .find(|o| o.name().eq_ignore_ascii_case(s))
        .unwrap_or_else(|| panic!("unary {s}"))
}

fn shift(s: &str) -> Shift {
    match s {
        "Rol" => Shift::Rol,
        "Ror" => Shift::Ror,
        "Shl" => Shift::Shl,
        "Shr" => Shift::Shr,
        "Sar" => Shift::Sar,
        _ => panic!("shift {s}"),
    }
}

fn cond(s: &str) -> Cond {
    const ALL: [(&str, Cond); 16] = [
        ("O", Cond::O),
        ("No", Cond::No),
        ("B", Cond::B),
        ("Ae", Cond::Ae),
        ("E", Cond::E),
        ("Ne", Cond::Ne),
        ("Be", Cond::Be),
        ("A", Cond::A),
        ("S", Cond::S),
        ("Ns", Cond::Ns),
        ("P", Cond::P),
        ("Np", Cond::Np),
        ("L", Cond::L),
        ("Ge", Cond::Ge),
        ("Le", Cond::Le),
        ("G", Cond::G),
    ];

    ALL.iter()
        .find(|(n, _)| *n == s)
        .unwrap_or_else(|| panic!("condition {s}"))
        .1
}

fn farith(s: &str) -> FArith {
    match s {
        "Add" => FArith::Add,
        "Sub" => FArith::Sub,
        "Mul" => FArith::Mul,
        "Div" => FArith::Div,
        "Sqrt" => FArith::Sqrt,
        _ => panic!("float operation {s}"),
    }
}

fn ext_op(s: &str) -> ExtOp {
    use ExtOp as E;

    match s {
        "Popcnt" => E::Popcnt,
        "Lzcnt" => E::Lzcnt,
        "Tzcnt" => E::Tzcnt,
        "Blsr" => E::Blsr,
        "Blsi" => E::Blsi,
        "Blsmsk" => E::Blsmsk,
        "Andn" => E::Andn,
        "Bextr" => E::Bextr,
        "Bzhi" => E::Bzhi,
        "Pdep" => E::Pdep,
        "Pext" => E::Pext,
        "Shlx" => E::Shlx,
        "Shrx" => E::Shrx,
        "Sarx" => E::Sarx,
        "Mulx" => E::Mulx,
        "Crc32" => E::Crc32,
        "Adcx" => E::Adcx,
        "Adox" => E::Adox,
        "MovbeLoad" => E::MovbeLoad,
        "MovbeStore" => E::MovbeStore,
        "Aesenc" => E::Aesenc,
        "Aesenclast" => E::Aesenclast,
        "Aesdec" => E::Aesdec,
        "Aesdeclast" => E::Aesdeclast,
        "Aesimc" => E::Aesimc,
        _ => {
            let (name, imm) = s
                .split_once(':')
                .unwrap_or_else(|| panic!("ext operation {s}"));
            let imm = imm.parse().unwrap();

            match name {
                "Rorx" => E::Rorx(imm),
                "Aeskeygenassist" => E::Aeskeygenassist(imm),
                "Pclmulqdq" => E::Pclmulqdq(imm),
                _ => panic!("ext operation {s}"),
            }
        }
    }
}

fn packed_op(name: &str) -> Packed {
    match name {
        "Movdqa" => Packed::Movdqa,
        "Paddb" => Packed::Paddb,
        "Paddw" => Packed::Paddw,
        "Paddd" => Packed::Paddd,
        "Paddq" => Packed::Paddq,
        "Psubb" => Packed::Psubb,
        "Psubw" => Packed::Psubw,
        "Psubd" => Packed::Psubd,
        "Psubq" => Packed::Psubq,
        "Pmullw" => Packed::Pmullw,
        "Pmuludq" => Packed::Pmuludq,
        "Pand" => Packed::Pand,
        "Pandn" => Packed::Pandn,
        "Por" => Packed::Por,
        "Pxor" => Packed::Pxor,
        "Pcmpeqb" => Packed::Pcmpeqb,
        "Pcmpeqw" => Packed::Pcmpeqw,
        "Pcmpeqd" => Packed::Pcmpeqd,
        "Pcmpgtb" => Packed::Pcmpgtb,
        "Pcmpgtw" => Packed::Pcmpgtw,
        "Pcmpgtd" => Packed::Pcmpgtd,
        "Pminub" => Packed::Pminub,
        "Pmaxub" => Packed::Pmaxub,
        "Pminsw" => Packed::Pminsw,
        "Pmaxsw" => Packed::Pmaxsw,
        "Punpcklbw" => Packed::Punpcklbw,
        "Punpcklwd" => Packed::Punpcklwd,
        "Punpckldq" => Packed::Punpckldq,
        "Punpcklqdq" => Packed::Punpcklqdq,
        "Punpckhbw" => Packed::Punpckhbw,
        "Packuswb" => Packed::Packuswb,
        "Paddusb" => Packed::Paddusb,
        "Addps" => Packed::Addps,
        "Addpd" => Packed::Addpd,
        "Subps" => Packed::Subps,
        "Subpd" => Packed::Subpd,
        "Mulps" => Packed::Mulps,
        "Mulpd" => Packed::Mulpd,
        "Minps" => Packed::Minps,
        "Minpd" => Packed::Minpd,
        "Maxps" => Packed::Maxps,
        "Maxpd" => Packed::Maxpd,
        other => panic!("unknown packed operation {other}"),
    }
}

/// `[r3+r9*4:16]`, `[r3:16]` or `[rip:s5:8]`.
pub(crate) fn mem(s: &str) -> Mem {
    let inner = s
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or_else(|| panic!("memory {s}"));
    let parts: Vec<&str> = inner.split(':').collect();

    if parts[0] == "rip" {
        return Mem::rip(sym(parts[1]), int(parts[2]) as i32);
    }

    let disp = int(parts[1]) as i32;

    match parts[0].split_once('+') {
        None => Mem::base(gpr(parts[0]), disp),
        Some((base, index)) => {
            let (index, scale) = index.split_once('*').unwrap();
            let scale = match scale {
                "1" => Scale::S1,
                "2" => Scale::S2,
                "4" => Scale::S4,
                "8" => Scale::S8,
                _ => panic!("scale {scale}"),
            };

            Mem {
                base: Base::Reg(gpr(base)),
                index: Some((gpr(index), scale)),
                disp,
            }
        }
    }
}

/// The method name and arguments of a call.
pub(crate) fn split(call: &str) -> (&str, Vec<&str>) {
    let (name, rest) = call
        .split_once('(')
        .unwrap_or_else(|| panic!("call {call}"));
    let args = rest
        .strip_suffix(')')
        .unwrap_or_else(|| panic!("call {call}"));

    (
        name,
        if args.is_empty() {
            Vec::new()
        } else {
            args.split(", ").collect()
        },
    )
}

/// `N` bytes of padding made of `nop`s of at most 15 bytes.
fn pad<E: Emit>(e: &mut E, n: u32) {
    for _ in 0..n / 15 {
        e.nop(15);
    }

    if !n.is_multiple_of(15) {
        e.nop((n % 15) as u8);
    }
}

/// Makes the call on `e`. A jump to `fwd:N` or `back:N` makes its label and `N` bytes of
/// padding around it; `sub_rsp_patchable(N)` patches the frame to `N`. Labels are resolved.
///
/// # Panics
/// On a call it cannot read.
pub(crate) fn run<E: Emit>(e: &mut E, call: &str) {
    let (name, a) = split(call);

    match name {
        "mov_rr" => e.mov_rr(size(a[0]), gpr(a[1]), gpr(a[2])),
        "mov_ri" => e.mov_ri(size(a[0]), gpr(a[1]), int(a[2])),
        "mov_rm" => e.mov_rm(size(a[0]), gpr(a[1]), &mem(a[2])),
        "mov_mr" => e.mov_mr(size(a[0]), &mem(a[1]), gpr(a[2])),
        "mov_mi" => e.mov_mi(size(a[0]), &mem(a[1]), imm(a[2])),
        "movzx_rr" => e.movzx_rr(size(a[0]), gpr(a[1]), gpr(a[2])),
        "movzx_rm" => e.movzx_rm(size(a[0]), gpr(a[1]), &mem(a[2])),
        "movsx_rr" => e.movsx_rr(size(a[0]), size(a[1]), gpr(a[2]), gpr(a[3])),
        "movsx_rm" => e.movsx_rm(size(a[0]), size(a[1]), gpr(a[2]), &mem(a[3])),
        "lea" => e.lea(gpr(a[0]), &mem(a[1])),
        "alu_rr" => e.alu_rr(alu(a[0]), size(a[1]), gpr(a[2]), gpr(a[3])),
        "alu_ri" => e.alu_ri(alu(a[0]), size(a[1]), gpr(a[2]), imm(a[3])),
        "alu_rm" => e.alu_rm(alu(a[0]), size(a[1]), gpr(a[2]), &mem(a[3])),
        "alu_mr" => e.alu_mr(alu(a[0]), size(a[1]), &mem(a[2]), gpr(a[3])),
        "alu_mi" => e.alu_mi(alu(a[0]), size(a[1]), &mem(a[2]), imm(a[3])),
        "test_rr" => e.test_rr(size(a[0]), gpr(a[1]), gpr(a[2])),
        "test_ri" => e.test_ri(size(a[0]), gpr(a[1]), imm(a[2])),
        "imul_rr" => e.imul_rr(size(a[0]), gpr(a[1]), gpr(a[2])),
        "imul_rri" => e.imul_rri(size(a[0]), gpr(a[1]), gpr(a[2]), imm(a[3])),
        "unary_r" => e.unary_r(unary(a[0]), size(a[1]), gpr(a[2])),
        "sign_extend_acc" => e.sign_extend_acc(size(a[0])),
        "shift_ri" => e.shift_ri(shift(a[0]), size(a[1]), gpr(a[2]), int(a[3]) as u8),
        "shift_cl" => e.shift_cl(shift(a[0]), size(a[1]), gpr(a[2])),
        "bswap" => e.bswap(size(a[0]), gpr(a[1])),
        "bsf" => e.bsf(size(a[0]), gpr(a[1]), gpr(a[2])),
        "bsr" => e.bsr(size(a[0]), gpr(a[1]), gpr(a[2])),
        "setcc" => e.setcc(cond(a[0]), gpr(a[1])),
        "cmovcc" => e.cmovcc(cond(a[0]), size(a[1]), gpr(a[2]), gpr(a[3])),
        "jmp" => {
            let (l, back, n) = label_arg(e, a[0]);

            if back {
                e.bind(l);
                pad(e, n);
                e.jmp(l);
            } else {
                e.jmp(l);
                pad(e, n);
                e.bind(l);
            }
        }
        "call" => {
            let (l, back, n) = label_arg(e, a[0]);

            if back {
                e.bind(l);
                pad(e, n);
                e.call(l);
            } else {
                e.call(l);
                pad(e, n);
                e.bind(l);
            }
        }
        "jcc" => {
            let (l, back, n) = label_arg(e, a[1]);

            if back {
                e.bind(l);
                pad(e, n);
                e.jcc(cond(a[0]), l);
            } else {
                e.jcc(cond(a[0]), l);
                pad(e, n);
                e.bind(l);
            }
        }
        "jmp_r" => e.jmp_r(gpr(a[0])),
        "jmp_m" => e.jmp_m(&mem(a[0])),
        "call_sym" => e.call_sym(
            sym(a[0]),
            match a[1] {
                "X64Pc32" => RelocKind::X64Pc32,
                "X64Plt32" => RelocKind::X64Plt32,
                k => panic!("call kind {k}"),
            },
        ),
        "jmp_sym" => e.jmp_sym(
            sym(a[0]),
            match a[1] {
                "X64Pc32" => RelocKind::X64Pc32,
                "X64Plt32" => RelocKind::X64Plt32,
                k => panic!("call kind {k}"),
            },
        ),
        "call_r" => e.call_r(gpr(a[0])),
        "call_m" => e.call_m(&mem(a[0])),
        "ret" => e.ret(),
        "push" => e.push(gpr(a[0])),
        "pop" => e.pop(gpr(a[0])),
        "ud2" => e.ud2(),
        "int3" => e.int3(),
        "nop" => e.nop(a[0].parse().unwrap()),
        "sub_rsp_patchable" => {
            let token = e.sub_rsp_patchable();

            e.patch_frame(token, a.first().map_or(0, |n| n.parse().unwrap()));
        }
        "lea_sym" => e.lea_sym(gpr(a[0]), sym(a[1]), imm(a[2])),
        "mov_got" => e.mov_got(gpr(a[0]), sym(a[1])),
        "fmov_rr" => e.fmov_rr(prec(a[0]), xmm(a[1]), xmm(a[2])),
        "fmov_rm" => e.fmov_rm(prec(a[0]), xmm(a[1]), &mem(a[2])),
        "fmov_mr" => e.fmov_mr(prec(a[0]), &mem(a[1]), xmm(a[2])),
        "farith" => e.farith(farith(a[0]), prec(a[1]), xmm(a[2]), xmm(a[3])),
        "fcmp" => e.fcmp(prec(a[0]), xmm(a[1]), xmm(a[2])),
        "fbits_to_gpr" => e.fbits_to_gpr(prec(a[0]), gpr(a[1]), xmm(a[2])),
        "fbits_from_gpr" => e.fbits_from_gpr(prec(a[0]), xmm(a[1]), gpr(a[2])),
        "cvt_int_to_f" => e.cvt_int_to_f(size(a[0]), prec(a[1]), xmm(a[2]), gpr(a[3])),
        "cvt_f_to_int_trunc" => e.cvt_f_to_int_trunc(prec(a[0]), size(a[1]), gpr(a[2]), xmm(a[3])),
        "cvt_f_to_f" => e.cvt_f_to_f(prec(a[0]), xmm(a[1]), xmm(a[2])),
        "fxor" => e.fxor(prec(a[0]), xmm(a[1]), xmm(a[2])),
        "fand_m" => e.fand_m(prec(a[0]), xmm(a[1]), &mem(a[2])),
        "fxor_m" => e.fxor_m(prec(a[0]), xmm(a[1]), &mem(a[2])),
        "movdqu_rm" => e.movdqu_rm(xmm(a[0]), &mem(a[1])),
        "movdqu_mr" => e.movdqu_mr(&mem(a[0]), xmm(a[1])),
        "pmovmskb" => e.pmovmskb(gpr(a[0]), xmm(a[1])),
        "lock_cmpxchg" => e.lock_cmpxchg(size(a[0]), &mem(a[1]), gpr(a[2])),
        "xchg_mr" => e.xchg_mr(size(a[0]), &mem(a[1]), gpr(a[2])),
        "lock_xadd" => e.lock_xadd(size(a[0]), &mem(a[1]), gpr(a[2])),
        "lock_alu_mr" => e.lock_alu_mr(alu(a[0]), size(a[1]), &mem(a[2]), gpr(a[3])),
        "rep_movsb" => e.rep_movsb(),
        "rep_stosb" => e.rep_stosb(),
        "pause" => e.pause(),
        "fence" => e.fence(match a[0] {
            "Load" => Fence::Load,
            "Store" => Fence::Store,
            "Full" => Fence::Full,
            k => panic!("fence {k}"),
        }),
        "prefetch" => e.prefetch(
            match a[0] {
                "T0" => Prefetch::T0,
                "T1" => Prefetch::T1,
                "T2" => Prefetch::T2,
                "Nta" => Prefetch::Nta,
                k => panic!("prefetch {k}"),
            },
            &mem(a[1]),
        ),
        "fld_m80" => e.fld_m80(&mem(a[0])),
        "fstp_m80" => e.fstp_m80(&mem(a[0])),
        "cpuid" => e.cpuid(),
        "xgetbv" => e.xgetbv(),
        "rdtsc" => e.rdtsc(),
        "rdtscp" => e.rdtscp(),
        "rdrand" => e.rdrand(size(a[0]), gpr(a[1])),
        "rdseed" => e.rdseed(size(a[0]), gpr(a[1])),
        "syscall" => e.syscall(),
        "packed" => e.packed(packed_op(a[0]), xmm(a[1]), xmm(a[2])),
        "ypacked" => e.ypacked(packed_op(a[0]), xmm(a[1]), xmm(a[2])),
        "ypacked_imm" => {
            let op = match a[0] {
                "Pshufd" => PackedImm::Pshufd,
                "Cmpps" => PackedImm::Cmpps,
                _ => PackedImm::Cmppd,
            };

            e.ypacked_imm(op, xmm(a[1]), xmm(a[2]), a[3].parse().unwrap());
        }
        "ypacked_shift" => {
            let op = match a[0] {
                "Psllw" => PackedShift::Psllw,
                "Psrlw" => PackedShift::Psrlw,
                "Psllq" => PackedShift::Psllq,
                _ => PackedShift::Psrlq,
            };

            e.ypacked_shift(op, xmm(a[1]), a[2].parse().unwrap());
        }
        "ymovdqu_rm" => e.ymovdqu_rm(xmm(a[0]), &mem(a[1])),
        "ymovdqu_mr" => e.ymovdqu_mr(&mem(a[0]), xmm(a[1])),
        "ybroadcast" => e.ybroadcast(size(a[0]), xmm(a[1]), xmm(a[2])),
        "ybroadcast16" => e.ybroadcast16(xmm(a[0]), &mem(a[1])),
        "yshufb" => e.yshufb(xmm(a[0]), xmm(a[1])),
        "ypmovmskb" => e.ypmovmskb(gpr(a[0]), xmm(a[1])),
        "vmov_from_gpr" => e.vmov_from_gpr(size(a[0]), xmm(a[1]), gpr(a[2])),
        "vzeroupper" => e.vzeroupper(),
        "packed_imm" => {
            let op = match a[0] {
                "Pshufd" => PackedImm::Pshufd,
                "Cmpps" => PackedImm::Cmpps,
                _ => PackedImm::Cmppd,
            };

            e.packed_imm(op, xmm(a[1]), xmm(a[2]), a[3].parse().unwrap());
        }
        "packed_shift" => {
            let op = match a[0] {
                "Psllw" => PackedShift::Psllw,
                "Psrlw" => PackedShift::Psrlw,
                "Psllq" => PackedShift::Psllq,
                _ => PackedShift::Psrlq,
            };

            e.packed_shift(op, xmm(a[1]), a[2].parse().unwrap());
        }
        "ext" => e.ext(
            ext_op(a[0]),
            size(a[1]),
            gpr(a[2]).0,
            gpr(a[3]).0,
            gpr(a[4]).0,
        ),
        _ => panic!("unknown method in {call}"),
    }

    e.resolve().expect("labels resolve");
}

/// A label for a `fwd:N` or `back:N` argument: (label, is backward, N).
fn label_arg<E: Emit>(e: &mut E, arg: &str) -> (jaic_asm::Label, bool, u32) {
    let (dir, n) = arg.split_once(':').unwrap_or_else(|| panic!("label {arg}"));

    (e.label(), dir == "back", n.parse().unwrap())
}

/// The methods of the `Emit` trait, read from its source.
pub(crate) fn emit_methods() -> Vec<String> {
    let src = include_str!("../../src/x64/mod.rs");
    let body = &src[src.find("pub trait Emit").unwrap()..];

    body.lines()
        .filter_map(|l| l.trim().strip_prefix("fn "))
        .filter_map(|l| l.split_once('(').map(|(n, _)| n.to_string()))
        .collect()
}

/// The path of an LLVM tool from the pinned install.
///
/// # Panics
/// When no install has the tool, naming what to install.
pub(crate) fn llvm(tool: &str) -> std::path::PathBuf {
    jacket_config::llvm::tool(tool).unwrap_or_else(|e| panic!("{e}"))
}
