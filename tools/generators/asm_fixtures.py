#!/usr/bin/env python3
"""Write the x86-64 encoder fixtures: every `x64::Emit` method over a table of operand cases.

Each case is a call (`mov_rr(B4, r3, r9)`) and the AT&T text this script writes for it: the
statement of what the call means, which the Rust code has no part in. The text is
assembled by `llvm-mc` and the bytes (and relocations) it produces are stored with the call:

    call = hex | asm | relocs

`relocs` is a comma-separated list of `offset:Kind:symbol:addend`; several lines of `asm` are
joined with a backslash and an `n`. `crates/jaic-asm/tests/x64.rs` replays every row through `Asm`
and compares bytes.

`--sweep N [SEED]` prints `call | asm` for N calls with random registers, memory operands and
immediates (no symbols or labels), for the `#[ignore]`d sweep test.

Operands: `rN` a general register, `xN` an `xmm` register, `sN` a symbol, `B1`..`B8` a size,
`[r3+r9*4:16]` a memory operand (`[rip:s5:8]` for `rip`-relative), `fwd:N` and `back:N` a label
`N` bytes of padding ahead of or behind a jump.
"""

import os
import random
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from generators.jai_codegen import generator_parser, write_or_check
from toolkit.repo import ROOT

OUTPUTS = ["crates/jaic-asm/tests/fixtures/x64.txt"]
FORMATTED = False

LLVM = Path(os.environ.get("LLVM_BIN", "/usr/lib/llvm-23/bin"))
TRIPLE = "x86_64-unknown-linux-gnu"

R64 = ["rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi"] + [f"r{n}" for n in range(8, 16)]
R32 = ["eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi"] + [f"r{n}d" for n in range(8, 16)]
R16 = ["ax", "cx", "dx", "bx", "sp", "bp", "si", "di"] + [f"r{n}w" for n in range(8, 16)]
R8 = ["al", "cl", "dl", "bl", "spl", "bpl", "sil", "dil"] + [f"r{n}b" for n in range(8, 16)]
REGS = {"B1": R8, "B2": R16, "B4": R32, "B8": R64}
SUFFIX = {"B1": "b", "B2": "w", "B4": "l", "B8": "q"}
SIZES = ["B1", "B2", "B4", "B8"]
WIDE = ["B2", "B4", "B8"]
ALU = ["Add", "Or", "Adc", "Sbb", "And", "Sub", "Xor", "Cmp"]
SHIFTS = [("Rol", "rol"), ("Ror", "ror"), ("Shl", "shl"), ("Shr", "shr"), ("Sar", "sar")]
CONDS = ["O", "No", "B", "Ae", "E", "Ne", "Be", "A", "S", "Ns", "P", "Np", "L", "Ge", "Le", "G"]
COND_TEXT = [name.lower() for name in CONDS]
PRECS = [("F32", "ss"), ("F64", "sd")]
FARITH = [("Add", "add"), ("Sub", "sub"), ("Mul", "mul"), ("Div", "div"), ("Sqrt", "sqrt")]

# Register pairs: across the REX boundary, the byte registers that need a prefix, and the repeats.
PAIRS = [
    (0, 1), (1, 0), (4, 5), (5, 4), (6, 7), (7, 6), (3, 8), (8, 3), (8, 9), (10, 11), (12, 13),
    (13, 12), (14, 15), (15, 4), (4, 15), (4, 4), (0, 0), (9, 0), (2, 12), (15, 15), (3, 2),
]
XPAIRS = [(0, 1), (1, 0), (8, 1), (1, 8), (7, 9), (9, 7), (15, 15), (0, 0), (3, 12), (12, 3)]

# Memory shapes: (base, index, scale, displacement); a base of "s<n>" is `rip` + symbol n.
SHAPES = []
for base in range(16):
    SHAPES.append((base, None, 1, 0))
for base in (0, 4, 5, 12, 13, 15):
    for disp in (1, -1, 127, -128, 128, -129, 1000, 0x7FFFFFFF, -0x80000000):
        SHAPES.append((base, None, 1, disp))
SHAPES += [
    (0, 1, 1, 0), (3, 5, 2, 8), (5, 0, 8, 0), (12, 13, 4, -8), (13, 12, 2, 100), (15, 14, 8, 1000),
    (8, 15, 1, 0), (4, 3, 4, 16), (0, 13, 1, 0), (7, 1, 8, -129), (4, 12, 2, 0), (13, 8, 8, 127),
    (5, 9, 4, 128), (12, 0, 1, 0x7FFFFFFF),
    ("s0", None, 1, 0), ("s1", None, 1, 8), ("s2", None, 1, -8), ("s3", None, 1, 1000),
    ("s4", None, 1, 100000), ("s9", None, 1, -100000),
]

build_shapes = list(SHAPES)

IMM8 = {
    "B1": [0, 1, -1, 127, -128, 255, 100, -2],
    "B2": [0, 1, -1, 127, -128, 128, -129, 255, 256, 32767, -32768, 1000, -1000],
    "B4": [0, 1, -1, 127, -128, 128, -129, 255, 256, 32767, -32768, 65536, 0x7FFFFFFF, -0x80000000, 1000000],
}
IMM8["B8"] = IMM8["B4"]
REG_CYCLE = [0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 13, 15]


# `--sweep` puts random `mov` immediates here, per size.
EXTRA = {}


def randomize(rng):
    """Replaces the operand tables `build` draws from with random ones."""
    global PAIRS, XPAIRS, SHAPES, REG_CYCLE
    PAIRS = [(rng.randrange(16), rng.randrange(16)) for _ in range(21)]
    XPAIRS = [(rng.randrange(16), rng.randrange(16)) for _ in range(10)]
    REG_CYCLE = [rng.randrange(16) for _ in range(12)]

    def disp():
        return rng.choice([0, rng.randrange(-128, 128), rng.choice([127, 128, -128, -129]),
                           rng.randrange(-2**31, 2**31), rng.randrange(-2048, 2048)])

    SHAPES = []
    for _ in range(len(build_shapes)):
        if rng.randrange(3):
            SHAPES.append((rng.randrange(16), None, 1, disp()))
        else:
            index = rng.choice([n for n in range(16) if n != 4])
            SHAPES.append((rng.randrange(16), index, rng.choice([1, 2, 4, 8]), disp()))
    for size, (low, high) in {"B1": (-128, 256), "B2": (-2**15, 2**16), "B4": (-2**31, 2**31)}.items():
        IMM8[size] = [rng.randrange(low, high) for _ in IMM8[size]]
    IMM8["B8"] = IMM8["B4"]
    for size, bits in (("B1", 8), ("B2", 16), ("B4", 32), ("B8", 64)):
        EXTRA[size] = [rng.randrange(-2**(bits - 1), 2**(bits - 1)) >> rng.randrange(bits) for _ in range(40)]


def mem(shape):
    """(call text, AT&T text) of a memory shape."""
    base, index, scale, disp = shape
    if isinstance(base, str):
        call = f"[rip:{base}:{disp}]"
        text = f"sym{base[1:]}" + (f"{disp:+d}" if disp else "") + "(%rip)"
        return call, text
    call = f"[r{base}" + (f"+r{index}*{scale}" if index is not None else "") + f":{disp}]"
    text = (str(disp) if disp else "") + f"(%{R64[base]}"
    if index is not None:
        text += f",%{R64[index]},{scale}"
    return call, text + ")"


def gp(size, n):
    return f"%{REGS[size][n]}"


def xm(n):
    return f"%xmm{n}"


class Rows:
    """The rows of one method."""

    def __init__(self):
        self.rows = []

    def add(self, method, args, asm, obj=False):
        self.rows.append((f"{method}({', '.join(str(a) for a in args)})", asm if isinstance(asm, list) else [asm], obj))


def shaped(size_cycle):
    """(shape index, shape, size, register number) over every shape."""
    for i, shape in enumerate(SHAPES):
        yield shape, size_cycle[i % len(size_cycle)], (i * 3 + 1) % 16


def build():
    """Every method's rows, keyed by method name, in declaration order."""
    out = {}

    def method(name):
        out[name] = Rows()
        return out[name]

    r = method("mov_rr")
    for s in SIZES:
        for d, c in PAIRS:
            r.add("mov_rr", [s, f"r{d}", f"r{c}"], f"mov{SUFFIX[s]}\t{gp(s, c)}, {gp(s, d)}")

    r = method("mov_ri")
    imms = {
        "B1": [0, 1, -1, 127, -128, 255, 100, -2],
        "B2": [0, 1, -1, 127, -128, 128, 255, 256, 32767, -32768, 65535, 1000],
        "B4": [0, 1, -1, 127, -128, 128, 255, 65536, 0x7FFFFFFF, -0x80000000, 0xFFFFFFFF, 0x80000000],
        "B8": [0, 1, -1, 127, -128, 128, -129, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF, 0x100000000,
               -0x80000000, -0x80000001, 2**63 - 1, -(2**63), 0x123456789ABCDEF, 5],
    }
    for s in SIZES:
        for i, imm in enumerate(imms[s] + EXTRA.get(s, [])):
            for n in (REG_CYCLE[i % len(REG_CYCLE)], REG_CYCLE[(i + 5) % len(REG_CYCLE)]):
                if s == "B8" and 0 <= imm <= 0xFFFFFFFF:
                    text = f"movl\t${imm}, {gp('B4', n)}"
                elif s == "B8" and not -(2**31) <= imm < 2**31:
                    text = f"movabsq\t${imm}, {gp(s, n)}"
                else:
                    text = f"mov{SUFFIX[s]}\t${imm}, {gp(s, n)}"
                r.add("mov_ri", [s, f"r{n}", imm], text)

    r = method("mov_rm")
    for shape, s, n in shaped(SIZES):
        call, text = mem(shape)
        r.add("mov_rm", [s, f"r{n}", call], f"mov{SUFFIX[s]}\t{text}, {gp(s, n)}")

    r = method("mov_mr")
    for shape, s, n in shaped(SIZES):
        call, text = mem(shape)
        r.add("mov_mr", [s, call, f"r{n}"], f"mov{SUFFIX[s]}\t{gp(s, n)}, {text}")

    r = method("mov_mi")
    for i, (shape, s, _) in enumerate(shaped(SIZES)):
        call, text = mem(shape)
        imm = IMM8[s][i % len(IMM8[s])]
        r.add("mov_mi", [s, call, imm], f"mov{SUFFIX[s]}\t${imm}, {text}")

    r = method("movzx_rr")
    for f in ("B1", "B2", "B4"):
        for d, c in PAIRS:
            if f == "B1":
                text = f"movzbl\t{gp('B1', c)}, {gp('B4', d)}"
            elif f == "B2":
                text = f"movzwl\t{gp('B2', c)}, {gp('B4', d)}"
            else:
                text = f"movl\t{gp('B4', c)}, {gp('B4', d)}"
            r.add("movzx_rr", [f, f"r{d}", f"r{c}"], text)

    r = method("movzx_rm")
    for shape, s, n in shaped(["B1", "B2", "B4"]):
        call, mt = mem(shape)
        name = {"B1": "movzbl", "B2": "movzwl", "B4": "movl"}[s]
        r.add("movzx_rm", [s, f"r{n}", call], f"{name}\t{mt}, {gp('B4', n)}")

    combos = [("B1", "B2"), ("B1", "B4"), ("B1", "B8"), ("B2", "B4"), ("B2", "B8"), ("B4", "B8")]
    r = method("movsx_rr")
    for f, t in combos:
        for d, c in PAIRS:
            r.add("movsx_rr", [f, t, f"r{d}", f"r{c}"], f"movs{SUFFIX[f]}{SUFFIX[t]}\t{gp(f, c)}, {gp(t, d)}")

    r = method("movsx_rm")
    for i, (shape, _, n) in enumerate(shaped(SIZES)):
        f, t = combos[i % len(combos)]
        call, mt = mem(shape)
        r.add("movsx_rm", [f, t, f"r{n}", call], f"movs{SUFFIX[f]}{SUFFIX[t]}\t{mt}, {gp(t, n)}")

    r = method("lea")
    for shape, _, n in shaped(SIZES):
        call, mt = mem(shape)
        r.add("lea", [f"r{n}", call], f"leaq\t{mt}, {gp('B8', n)}")

    r = method("alu_rr")
    for k, op in enumerate(ALU):
        for s in SIZES:
            for d, c in PAIRS[k % 3::7]:
                r.add("alu_rr", [op, s, f"r{d}", f"r{c}"], f"{op.lower()}{SUFFIX[s]}\t{gp(s, c)}, {gp(s, d)}")

    r = method("alu_ri")
    for k, op in enumerate(ALU):
        for s in SIZES:
            for i, imm in enumerate(IMM8[s]):
                n = 0 if i % 3 == 0 else REG_CYCLE[(i + k) % len(REG_CYCLE)]
                r.add("alu_ri", [op, s, f"r{n}", imm], f"{op.lower()}{SUFFIX[s]}\t${imm}, {gp(s, n)}")

    r = method("alu_rm")
    for i, (shape, s, n) in enumerate(shaped(SIZES)):
        op = ALU[i % 8]
        call, mt = mem(shape)
        r.add("alu_rm", [op, s, f"r{n}", call], f"{op.lower()}{SUFFIX[s]}\t{mt}, {gp(s, n)}")

    r = method("alu_mr")
    for i, (shape, s, n) in enumerate(shaped(SIZES)):
        op = ALU[i % 8]
        call, mt = mem(shape)
        r.add("alu_mr", [op, s, call, f"r{n}"], f"{op.lower()}{SUFFIX[s]}\t{gp(s, n)}, {mt}")

    r = method("alu_mi")
    for i, (shape, s, _) in enumerate(shaped(SIZES)):
        op = ALU[i % 8]
        call, mt = mem(shape)
        imm = IMM8[s][i % len(IMM8[s])]
        r.add("alu_mi", [op, s, call, imm], f"{op.lower()}{SUFFIX[s]}\t${imm}, {mt}")

    r = method("test_rr")
    for s in SIZES:
        for a, b in PAIRS:
            r.add("test_rr", [s, f"r{a}", f"r{b}"], f"test{SUFFIX[s]}\t{gp(s, b)}, {gp(s, a)}")

    r = method("test_ri")
    for s in SIZES:
        for i, imm in enumerate(IMM8[s]):
            n = 0 if i % 3 == 0 else REG_CYCLE[(i + 2) % len(REG_CYCLE)]
            r.add("test_ri", [s, f"r{n}", imm], f"test{SUFFIX[s]}\t${imm}, {gp(s, n)}")

    r = method("imul_rr")
    for s in WIDE:
        for d, c in PAIRS:
            r.add("imul_rr", [s, f"r{d}", f"r{c}"], f"imul{SUFFIX[s]}\t{gp(s, c)}, {gp(s, d)}")

    r = method("imul_rri")
    for s in WIDE:
        for i, imm in enumerate(IMM8[s]):
            d, c = PAIRS[i % len(PAIRS)]
            r.add("imul_rri", [s, f"r{d}", f"r{c}", imm], f"imul{SUFFIX[s]}\t${imm}, {gp(s, c)}, {gp(s, d)}")

    r = method("unary_r")
    for op in ("Mul", "Imul", "Div", "Idiv", "Neg", "Not"):
        for s in SIZES:
            for n in range(16):
                r.add("unary_r", [op, s, f"r{n}"], f"{op.lower()}{SUFFIX[s]}\t{gp(s, n)}")

    r = method("sign_extend_acc")
    for s, text in zip(SIZES, ["cbtw", "cwtd", "cltd", "cqto"]):
        r.add("sign_extend_acc", [s], text)

    r = method("shift_ri")
    for op, text in SHIFTS:
        for s in SIZES:
            for i, count in enumerate([1, 2, 5, 31, 63, 127, 255]):
                n = REG_CYCLE[(i * 2 + len(text)) % len(REG_CYCLE)]
                r.add("shift_ri", [op, s, f"r{n}", count], f"{text}{SUFFIX[s]}\t${count}, {gp(s, n)}")

    r = method("shift_cl")
    for op, text in SHIFTS:
        for s in SIZES:
            for n in (0, 1, 4, 5, 7, 8, 13, 15):
                r.add("shift_cl", [op, s, f"r{n}"], f"{text}{SUFFIX[s]}\t%cl, {gp(s, n)}")

    r = method("bswap")
    for s in ("B4", "B8"):
        for n in range(16):
            r.add("bswap", [s, f"r{n}"], f"bswap\t{gp(s, n)}")

    for name in ("bsf", "bsr"):
        r = method(name)
        for s in WIDE:
            for d, c in PAIRS:
                r.add(name, [s, f"r{d}", f"r{c}"], f"{name}{SUFFIX[s]}\t{gp(s, c)}, {gp(s, d)}")

    r = method("setcc")
    for k, cond in enumerate(CONDS):
        for n in (0, 4, 7, 9, 13)[: 5]:
            r.add("setcc", [cond, f"r{(n + k) % 16}"], f"set{COND_TEXT[k]}\t{gp('B1', (n + k) % 16)}")

    r = method("cmovcc")
    for k, cond in enumerate(CONDS):
        for s in WIDE:
            d, c = PAIRS[(k * 3 + SIZES.index(s)) % len(PAIRS)]
            r.add("cmovcc", [cond, s, f"r{d}", f"r{c}"], f"cmov{COND_TEXT[k]}{SUFFIX[s]}\t{gp(s, c)}, {gp(s, d)}")

    # Jumps: `N` bytes of padding between the jump and its label (`.nops 15` lines, then the rest).
    def padding(n):
        return ["\t.nops\t15"] * (n // 15) + ([f"\t.nops\t{n % 15}"] if n % 15 else [])

    distances = [0, 1, 5, 14, 15, 16, 100, 126, 127, 128, 129, 200, 1000]
    r = method("jmp")
    for n in distances:
        r.add("jmp", [f"fwd:{n}"], ["\tjmp\t.L0_0"] + padding(n) + [".L0_0:"], obj=True)
        r.add("jmp", [f"back:{n}"], [".L0_0:"] + padding(n) + ["\tjmp\t.L0_0"], obj=True)

    r = method("call")
    for n in distances:
        r.add("call", [f"fwd:{n}"], ["\tcall\t.L0_0"] + padding(n) + [".L0_0:"], obj=True)
        r.add("call", [f"back:{n}"], [".L0_0:"] + padding(n) + ["\tcall\t.L0_0"], obj=True)

    r = method("jmp_sym")
    # llvm-mc takes the one-byte form for a symbol unless told not to; the encoder always writes
    # the four-byte one.
    for n in (0, 1, 2, 3, 7, 100, 4000, 65536, 99, 12):
        r.add("jmp_sym", [f"s{n}", "X64Pc32"], f"{{disp32}} jmp\tsym{n}")
        r.add("jmp_sym", [f"s{n}", "X64Plt32"], f"{{disp32}} jmp\tsym{n}@PLT")

    r = method("jcc")
    for k, cond in enumerate(CONDS):
        n = distances[k % len(distances)]
        r.add("jcc", [cond, f"fwd:{n}"], [f"\tj{COND_TEXT[k]}\t.L0_0"] + padding(n) + [".L0_0:"], obj=True)
        r.add("jcc", [cond, f"back:{n}"], [".L0_0:"] + padding(n) + [f"\tj{COND_TEXT[k]}\t.L0_0"], obj=True)

    r = method("jmp_r")
    for n in range(16):
        r.add("jmp_r", [f"r{n}"], f"jmp\t*{gp('B8', n)}")

    r = method("jmp_m")
    for shape in SHAPES:
        call, mt = mem(shape)
        r.add("jmp_m", [call], f"jmp\t*{mt}")

    r = method("call_sym")
    for n in (0, 1, 2, 3, 7, 100, 4000, 65536, 99, 12):
        r.add("call_sym", [f"s{n}", "X64Pc32"], f"call\tsym{n}")
        r.add("call_sym", [f"s{n}", "X64Plt32"], f"call\tsym{n}@PLT")

    r = method("call_r")
    for n in range(16):
        r.add("call_r", [f"r{n}"], f"call\t*{gp('B8', n)}")

    r = method("call_m")
    for shape in SHAPES:
        call, mt = mem(shape)
        r.add("call_m", [call], f"call\t*{mt}")

    for name, text in (("ret", "ret"), ("ud2", "ud2"), ("int3", "int3"), ("pause", "pause"), ("cpuid", "cpuid"),
                       ("xgetbv", "xgetbv"), ("rdtsc", "rdtsc"), ("rdtscp", "rdtscp"),
                       ("syscall", "syscall"), ("rep_movsb", "rep movsb"), ("rep_stosb", "rep stosb")):
        method(name).add(name, [], text)

    for name, text in (("push", "pushq"), ("pop", "popq")):
        r = method(name)
        for n in range(16):
            r.add(name, [f"r{n}"], f"{text}\t{gp('B8', n)}")

    r = method("nop")
    for n in range(1, 31):
        r.add("nop", [n], f".nops\t{n}", obj=True)

    # llvm-mc picks `sub rsp, imm8` for a small frame; the contract is always `imm32`, so the
    # sizes here are the ones that do not fit eight bits. Small sizes are unit tests.
    r = method("sub_rsp_patchable")
    for size in (128, 129, 130, 200, 255, 256, 257, 1000, 4096, 4104, 8192, 32768, 65535, 65536, 65537, 100000, 1 << 20,
                 1 << 24, 0x7FFFFFF0, 0x7FFFFFFF):
        r.add("sub_rsp_patchable", [size], f"subq\t${size}, %rsp")

    r = method("lea_sym")
    for i, addend in enumerate([0, 8, -8, 1, -1, 127, 128, 1000, -1000, 0x40000000, -0x40000000]):
        for n in (REG_CYCLE[i % len(REG_CYCLE)], (i * 5 + 3) % 16):
            r.add("lea_sym", [f"r{n}", f"s{i}", addend],
                  f"leaq\tsym{i}" + (f"{addend:+d}" if addend else "") + f"(%rip), {gp('B8', n)}")

    r = method("mov_got")
    for k in range(32):
        n = k % 16
        r.add("mov_got", [f"r{n}", f"s{k * 3}"], f"movq\tsym{k * 3}@GOTPCREL(%rip), {gp('B8', n)}")

    r = method("fmov_rr")
    for p, _ in PRECS:
        for d, c in XPAIRS:
            r.add("fmov_rr", [p, f"x{d}", f"x{c}"], f"movaps\t{xm(c)}, {xm(d)}")

    r = method("fmov_rm")
    for i, (shape, _, n) in enumerate(shaped(["F32", "F64"])):
        p, ps = PRECS[i % 2]
        call, mt = mem(shape)
        r.add("fmov_rm", [p, f"x{n}", call], f"mov{ps}\t{mt}, {xm(n)}")

    r = method("fmov_mr")
    for i, (shape, _, n) in enumerate(shaped(["F32", "F64"])):
        p, ps = PRECS[i % 2]
        call, mt = mem(shape)
        r.add("fmov_mr", [p, call, f"x{n}"], f"mov{ps}\t{xm(n)}, {mt}")

    r = method("farith")
    for op, text in FARITH:
        for p, ps in PRECS:
            for d, c in XPAIRS:
                r.add("farith", [op, p, f"x{d}", f"x{c}"], f"{text}{ps}\t{xm(c)}, {xm(d)}")

    r = method("fcmp")
    for p, ps in PRECS:
        for a, b in XPAIRS:
            r.add("fcmp", [p, f"x{a}", f"x{b}"], f"ucomis{ps[1]}\t{xm(b)}, {xm(a)}")

    r = method("fbits_to_gpr")
    for p, _ in PRECS:
        size = "B4" if p == "F32" else "B8"
        for x, g in XPAIRS:
            r.add("fbits_to_gpr", [p, f"r{g}", f"x{x}"],
                  f"{'movd' if p == 'F32' else 'movq'}\t{xm(x)}, {gp(size, g)}")

    r = method("fbits_from_gpr")
    for p, _ in PRECS:
        size = "B4" if p == "F32" else "B8"
        for x, g in XPAIRS:
            r.add("fbits_from_gpr", [p, f"x{x}", f"r{g}"],
                  f"{'movd' if p == 'F32' else 'movq'}\t{gp(size, g)}, {xm(x)}")

    r = method("cvt_int_to_f")
    for s in ("B4", "B8"):
        for p, ps in PRECS:
            for x, g in XPAIRS:
                r.add("cvt_int_to_f", [s, p, f"x{x}", f"r{g}"], f"cvtsi2{ps}{SUFFIX[s]}\t{gp(s, g)}, {xm(x)}")

    r = method("cvt_f_to_int_trunc")
    for s in ("B4", "B8"):
        for p, ps in PRECS:
            for x, g in XPAIRS:
                r.add("cvt_f_to_int_trunc", [p, s, f"r{g}", f"x{x}"], f"cvtt{ps}2si\t{xm(x)}, {gp(s, g)}")

    r = method("cvt_f_to_f")
    for p, _ in PRECS:
        for d, c in XPAIRS:
            r.add("cvt_f_to_f", [p, f"x{d}", f"x{c}"], f"{'cvtss2sd' if p == 'F32' else 'cvtsd2ss'}\t{xm(c)}, {xm(d)}")

    r = method("fxor")
    for p, _ in PRECS:
        for d, c in XPAIRS:
            r.add("fxor", [p, f"x{d}", f"x{c}"], f"{'xorps' if p == 'F32' else 'xorpd'}\t{xm(c)}, {xm(d)}")

    for name, ps_name, pd_name in (("fand_m", "andps", "andpd"), ("fxor_m", "xorps", "xorpd")):
        r = method(name)
        for i, (shape, _, n) in enumerate(shaped(["F32", "F64"])):
            p = PRECS[i % 2][0]
            call, mt = mem(shape)
            r.add(name, [p, f"x{n}", call], f"{ps_name if p == 'F32' else pd_name}\t{mt}, {xm(n)}")

    r = method("movdqu_rm")
    for shape, _, n in shaped(SIZES):
        call, mt = mem(shape)
        r.add("movdqu_rm", [f"x{n}", call], f"movdqu\t{mt}, {xm(n)}")

    r = method("movdqu_mr")
    for shape, _, n in shaped(SIZES):
        call, mt = mem(shape)
        r.add("movdqu_mr", [call, f"x{n}"], f"movdqu\t{xm(n)}, {mt}")

    r = method("pmovmskb")
    for d, c in PAIRS:
        r.add("pmovmskb", [f"r{d}", f"x{c}"], f"pmovmskb\t{xm(c)}, {gp('B4', d)}")

    packed = (
        "Movdqa Paddb Paddw Paddd Paddq Psubb Psubw Psubd Psubq Pmullw Pmuludq Pand Pandn Por Pxor Pcmpeqb Pcmpeqw Pcmpeqd Pcmpgtb Pcmpgtw Pcmpgtd Pminub Pmaxub Pminsw Pmaxsw Punpcklbw Punpcklwd Punpckldq Punpcklqdq Punpckhbw Packuswb Paddusb Addps Addpd Subps Subpd Mulps Mulpd Minps Minpd Maxps Maxpd"
    ).split()
    r = method("packed")
    for i, (d, c) in enumerate(PAIRS * 3):
        op = packed[i % len(packed)]
        r.add("packed", [op, f"x{d}", f"x{c}"], f"{op.lower()}\t{xm(c)}, {xm(d)}")

    r = method("packed_imm")
    for i, (d, c) in enumerate(PAIRS * 2):
        op = ("Pshufd", "Cmpps", "Cmppd")[i % 3]
        imm = (0, 8, 39, 245, 255)[i % 5] if op == "Pshufd" else i % 5
        r.add("packed_imm", [op, f"x{d}", f"x{c}", str(imm)], f"{op.lower()}\t${imm}, {xm(c)}, {xm(d)}")

    r = method("packed_shift")
    for i, (d, _) in enumerate(PAIRS * 2):
        op = ("Psllw", "Psrlw", "Psllq", "Psrlq")[i % 4]
        count = (1, 7, 8, 32, 63)[i % 5]
        r.add("packed_shift", [op, f"x{d}", str(count)], f"{op.lower()}\t${count}, {xm(d)}")


    def ym(n):
        return f"%ymm{n}"

    r = method("ypacked")
    for i, (d, c) in enumerate(PAIRS * 3):
        op = packed[i % len(packed)]
        text = f"vmovdqa\t{ym(c)}, {ym(d)}" if op == "Movdqa" else f"v{op.lower()}\t{ym(c)}, {ym(d)}, {ym(d)}"
        # llvm-mc would swap the sources of float `+` and `*` for the shorter prefix, which changes
        # which NaN's payload the result has.
        if op in ("Addps", "Addpd", "Mulps", "Mulpd"):
            text = "{vex3} " + text if d < 8 <= c else text
        r.add("ypacked", [op, f"x{d}", f"x{c}"], text)
    for op in ("Addps", "Addpd", "Mulps", "Mulpd"):
        r.add("ypacked", [op, "x1", "x9"], f"{{vex3}} v{op.lower()}\t{ym(9)}, {ym(1)}, {ym(1)}")

    r = method("ypacked_imm")
    for i, (d, c) in enumerate(PAIRS * 2):
        op = ("Pshufd", "Cmpps", "Cmppd")[i % 3]
        imm = (0, 8, 39, 245, 255)[i % 5] if op == "Pshufd" else i % 5
        operands = f"{ym(c)}, {ym(d)}" if op == "Pshufd" else f"{ym(c)}, {ym(d)}, {ym(d)}"
        r.add("ypacked_imm", [op, f"x{d}", f"x{c}", str(imm)], f"v{op.lower()}\t${imm}, {operands}")

    r = method("ypacked_shift")
    for i, (d, _) in enumerate(PAIRS * 2):
        op = ("Psllw", "Psrlw", "Psllq", "Psrlq")[i % 4]
        count = (1, 7, 8, 32, 63)[i % 5]
        r.add("ypacked_shift", [op, f"x{d}", str(count)], f"v{op.lower()}\t${count}, {ym(d)}, {ym(d)}")

    r = method("ymovdqu_rm")
    for shape, _, n in shaped(SIZES):
        call, mt = mem(shape)
        r.add("ymovdqu_rm", [f"x{n}", call], f"vmovdqu\t{mt}, {ym(n)}")

    r = method("ymovdqu_mr")
    for shape, _, n in shaped(SIZES):
        call, mt = mem(shape)
        r.add("ymovdqu_mr", [call, f"x{n}"], f"vmovdqu\t{ym(n)}, {mt}")

    r = method("ybroadcast")
    for s, lane in zip(SIZES, "bwdq"):
        for d, c in PAIRS:
            r.add("ybroadcast", [s, f"x{d}", f"x{c}"], f"vpbroadcast{lane}\t{xm(c)}, {ym(d)}")

    r = method("ybroadcast16")
    for shape, _, n in shaped(SIZES):
        call, mt = mem(shape)
        r.add("ybroadcast16", [f"x{n}", call], f"vbroadcasti128\t{mt}, {ym(n)}")

    r = method("yshufb")
    for d, c in PAIRS:
        r.add("yshufb", [f"x{d}", f"x{c}"], f"vpshufb\t{ym(c)}, {ym(d)}, {ym(d)}")

    r = method("ypmovmskb")
    for d, c in PAIRS:
        r.add("ypmovmskb", [f"r{d}", f"x{c}"], f"vpmovmskb\t{ym(c)}, {gp('B4', d)}")

    r = method("vmov_from_gpr")
    for s, name in (("B4", "vmovd"), ("B8", "vmovq")):
        for d, c in PAIRS:
            r.add("vmov_from_gpr", [s, f"x{d}", f"r{c}"], f"{name}\t{gp(s, c)}, {xm(d)}")

    r = method("vzeroupper")
    # No operands: the rows are the same instruction, to the count every method has.
    for _ in range(20):
        r.add("vzeroupper", [], "vzeroupper")

    r = method("lock_cmpxchg")
    for shape, s, n in shaped(SIZES):
        call, mt = mem(shape)
        r.add("lock_cmpxchg", [s, call, f"r{n}"], f"lock cmpxchg{SUFFIX[s]}\t{gp(s, n)}, {mt}")

    r = method("xchg_mr")
    for shape, s, n in shaped(SIZES):
        call, mt = mem(shape)
        r.add("xchg_mr", [s, call, f"r{n}"], f"xchg{SUFFIX[s]}\t{gp(s, n)}, {mt}")

    r = method("lock_xadd")
    for shape, s, n in shaped(SIZES):
        call, mt = mem(shape)
        r.add("lock_xadd", [s, call, f"r{n}"], f"lock xadd{SUFFIX[s]}\t{gp(s, n)}, {mt}")

    # `lock cmp` is #UD: the method is for the read-modify-write operations.
    r = method("lock_alu_mr")
    lockable = [op for op in ALU if op != "Cmp"]
    for i, (shape, s, n) in enumerate(shaped(SIZES)):
        op = lockable[i % len(lockable)]
        call, mt = mem(shape)
        r.add("lock_alu_mr", [op, s, call, f"r{n}"], f"lock {op.lower()}{SUFFIX[s]}\t{gp(s, n)}, {mt}")

    r = method("fence")
    for kind, text in (("Load", "lfence"), ("Store", "sfence"), ("Full", "mfence")):
        r.add("fence", [kind], text)

    r = method("prefetch")
    names = [("T0", "prefetcht0"), ("T1", "prefetcht1"), ("T2", "prefetcht2"), ("Nta", "prefetchnta")]
    for i, shape in enumerate(SHAPES):
        hint, text = names[i % 4]
        call, mt = mem(shape)
        r.add("prefetch", [hint, call], f"{text}\t{mt}")

    for name, text in (("fld_m80", "fldt"), ("fstp_m80", "fstpt")):
        r = method(name)
        for shape in SHAPES:
            call, mt = mem(shape)
            r.add(name, [call], f"{text}\t{mt}")

    for name in ("rdrand", "rdseed"):
        r = method(name)
        for s in WIDE:
            for n in range(16):
                r.add(name, [s, f"r{n}"], f"{name}\t{gp(s, n)}")

    ext_rows(method("ext"))

    return out


def ext_rows(r):
    """`Emit::ext`: every operation at every size it has, over registers of both halves."""
    triples = [(0, 1, 2), (1, 2, 3), (3, 0, 9), (8, 9, 10), (15, 14, 13), (4, 5, 6), (5, 12, 4), (12, 13, 5),
               (7, 6, 7), (9, 3, 11)]

    def add(op, size, d, a, b, text):
        r.add("ext", [op, size, f"r{d}", f"r{a}", f"r{b}"], text)

    for d, a, b in triples:
        for s in ("B2", "B4", "B8"):
            for op in ("Popcnt", "Lzcnt", "Tzcnt"):
                add(op, s, d, a, 0, f"{op.lower()}\t{gp(s, a)}, {gp(s, d)}")
            add("MovbeLoad", s, d, a, 0, f"movbe\t({gp('B8', a)}), {gp(s, d)}")
            add("MovbeStore", s, d, a, 0, f"movbe\t{gp(s, d)}, ({gp('B8', a)})")
        for s in ("B4", "B8"):
            for op in ("Blsr", "Blsi", "Blsmsk"):
                add(op, s, d, a, 0, f"{op.lower()}\t{gp(s, a)}, {gp(s, d)}")
            for op in ("Andn", "Pdep", "Pext", "Mulx", "Bextr", "Bzhi", "Shlx", "Shrx", "Sarx"):
                add(op, s, d, a, b, f"{op.lower()}\t{gp(s, b)}, {gp(s, a)}, {gp(s, d)}")
            for imm in (0, 1, 31):
                add(f"Rorx:{imm}", s, d, a, 0, f"rorx\t${imm}, {gp(s, a)}, {gp(s, d)}")
            for op in ("Adcx", "Adox"):
                add(op, s, d, a, 0, f"{op.lower()}\t{gp(s, a)}, {gp(s, d)}")
        for s in ("B1", "B2", "B4", "B8"):
            acc = "B8" if s == "B8" else "B4"
            add("Crc32", s, d, a, 0, f"crc32{SUFFIX[s]}\t{gp(s, a)}, {gp(acc, d)}")
        for op in ("Aesenc", "Aesenclast", "Aesdec", "Aesdeclast", "Aesimc"):
            add(op, "B4", d, a, 0, f"{op.lower()}\t{xm(a)}, {xm(d)}")
        for imm in (0, 1, 16, 17, 255):
            add(f"Aeskeygenassist:{imm}", "B4", d, a, 0, f"aeskeygenassist\t${imm}, {xm(a)}, {xm(d)}")
            add(f"Pclmulqdq:{imm}", "B4", d, a, 0, f"pclmulqdq\t${imm}, {xm(a)}, {xm(d)}")


def parse_fixups(value):
    """(symbol, addend of the field) from llvm-mc's displayed fixup value."""
    import re

    match = re.match(r"(sym\d+)(@\w+)?((?:[+-]\d+)*)$", value)
    if not match:
        raise SystemExit(f"cannot read the fixup value {value!r}")
    shown = sum(int(t) for t in re.findall(r"[+-]\d+", match.group(3)))
    # llvm-mc shows the displacement before the `-4` the x86-64 field carries.
    return match.group(1), shown - 4


def run_mc(args, text):
    result = subprocess.run([str(LLVM / "llvm-mc"), f"-triple={TRIPLE}", *args], input=text, text=True,
                            capture_output=True, encoding="utf-8")
    if result.returncode != 0:
        raise SystemExit(f"llvm-mc failed:\n{result.stderr}\n{text[:2000]}")
    return result.stdout


def encode_batch(rows):
    """[(hex, relocs)] for the rows assembled in one `llvm-mc --show-encoding` run."""
    import re

    text = "".join(line + "\n" for _, asm, _ in rows for line in asm)
    lines = run_mc(["--show-encoding"], text).splitlines()
    results = []
    for line in lines:
        found = re.search(r"# encoding: \[(.*)\]", line)
        if found:
            data = "".join("00" if b == "A" else b[2:] for b in found.group(1).split(","))
            results.append([data, []])
            continue
        fix = re.search(r"fixup A - offset: (\d+), value: (\S+), kind: (\S+)", line)
        if fix:
            sym, addend = parse_fixups(fix.group(2))
            kind = "X64Pc32"
            if "@GOTPCREL" in fix.group(2):
                kind = "X64GotPcRel"
            elif "@PLT" in fix.group(2):
                kind = "X64Plt32"
            results[-1][1].append(f"{fix.group(1)}:{kind}:{sym}:{addend}")
    if len(results) != len(rows):
        raise SystemExit(f"llvm-mc encoded {len(results)} instructions for {len(rows)} rows")
    return results


def encode_object(asm):
    """The `.text` bytes of one row assembled to an object with every jump in its long form."""
    with tempfile.TemporaryDirectory() as tmp:
        obj = Path(tmp) / "row.o"
        text = "".join(line + "\n" for line in asm)
        subprocess.run([str(LLVM / "llvm-mc"), f"-triple={TRIPLE}", "-filetype=obj", "-mc-relax-all", "-o",
                        str(obj)], input=text, text=True, check=True, encoding="utf-8")
        dump = subprocess.run([str(LLVM / "llvm-objdump"), "-s", "-j", ".text", str(obj)], text=True,
                              capture_output=True, check=True, encoding="utf-8").stdout
    data = ""
    for line in dump.splitlines():
        if line.startswith(" ") and line[1:5].strip():
            data += "".join(line[6:41].split())
    return data


def sweep(count, seed):
    """`count` random rows, as `call | asm`."""
    rng = random.Random(seed)
    rows = []
    while len(rows) < count:
        randomize(rng)
        drawn = [
            f"{call} | " + "\\n".join(line.lstrip("\t") for line in asm)
            for method in build().values()
            for call, asm, obj in method.rows
            if not obj and not any("sym" in line for line in asm)
        ]
        rows += rng.sample(drawn, min(len(drawn), count - len(rows)))
    return "".join(row + "\n" for row in rows)


def render():
    """The fixture text."""
    out = [
        "# Generated by tools/generators/asm_fixtures.py; do not edit.",
        "# call = hex | asm | relocs   (llvm-mc encodings of the asm column)",
    ]
    for name, rows in build().items():
        plain = [row for row in rows.rows if not row[2]]
        encoded = iter(encode_batch(plain)) if plain else iter(())
        for call, asm, obj in rows.rows:
            if obj:
                data, relocs = encode_object(asm), []
            else:
                data, relocs = next(encoded)
            text = "\\n".join(line.lstrip("\t").removeprefix("{disp32} ") for line in asm)
            out.append(f"{call} = {data} | {text} | {','.join(relocs)}")
    return "\n".join(out) + "\n"


def main():
    if sys.argv[1:2] == ["--sweep"]:
        sys.stdout.write(sweep(int(sys.argv[2]), int(sys.argv[3]) if len(sys.argv) > 3 else 0))
        return
    args = generator_parser(__doc__.split("\n")[0]).parse_args()
    if not (LLVM / "llvm-mc").is_file():
        sys.exit(f"{LLVM}/llvm-mc is missing: install LLVM 23 (apt install llvm-23) or set LLVM_BIN")
    write_or_check(ROOT / OUTPUTS[0], render(), args.check)


if __name__ == "__main__":
    main()
