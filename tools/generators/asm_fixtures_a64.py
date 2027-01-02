#!/usr/bin/env python3
"""Generate `crates/jaic-asm/tests/fixtures/a64.txt`: arm64 operand cases and the bytes `llvm-mc` gives them.

Usage:
    tools/generators/asm_fixtures_a64.py            write the fixture
    tools/generators/asm_fixtures_a64.py --check    fail when the fixture on disk is stale
    tools/generators/asm_fixtures_a64.py --sweep N [SEED]
                                                    print N random rows (no bytes) for the `#[ignore]`d sweep test

Each fixture line is `method(args) = hex | text`:

- `method(args)` is a call of the `jaic_asm::a64::Emit` method with operands spelled as the test's parser
  reads them (`X`, `x3`, `sp`, `zr`, `v7`, `B4`, `off(x1,8)`, `@+8` for "a label this many bytes ahead").
- `hex` is the bytes `llvm-mc -triple=aarch64` assembles `text` to, in memory order.
- `text` is the assembly this script writes for the same call, one instruction or label per `;`: the
  statement of what each method means, which the Rust code has no part in.

The Rust test replays every line through `Asm` and compares the bytes.
"""

from __future__ import annotations

import argparse
import random
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

OUTPUTS = ["crates/jaic-asm/tests/fixtures/a64.txt"]
FORMATTED = False
FIXTURE = ROOT / OUTPUTS[0]
LLVM = "/usr/lib/llvm-23/bin"
MAX_ROWS = 400
MIN_ROWS = 32

CONDS = ["eq", "ne", "hs", "lo", "mi", "pl", "vs", "vc", "hi", "ls", "ge", "lt", "gt", "le", "al", "nv"]


def cond_name(i: int) -> str:
    return CONDS[i][0].upper() + CONDS[i][1:]


# Operand sampling


class Ctx:
    """Hands out operand samples: deterministic and covering for the fixture, random for the sweep."""

    def __init__(self, i: int, rng: random.Random | None = None):
        self.i = i
        self.rng = rng
        self.digits = i
        self.total = 1
        self.slot = 0

    def pick(self, options):
        options = list(options)
        if self.rng is not None:
            return self.rng.choice(options)
        self.total *= len(options)
        n = len(options)
        value = options[self.digits % n]
        self.digits //= n
        return value

    def reg(self, avoid=(), top=32):
        """A register number below `top`; the fixture cycles through all of them."""
        while True:
            self.slot += 1
            if self.rng is not None:
                n = self.rng.randrange(top)
            else:
                n = (self.i * (2 * self.slot + 3) + self.slot * 11) % top
            if n not in avoid:
                return n
            if self.rng is None:
                self.i += 1

    def num(self, lo, hi, special=()):
        """An integer in [lo, hi]: `special` values and the bounds first in the fixture."""
        if self.rng is not None:
            return self.rng.choice(list(special) + [self.rng.randint(lo, hi)]) if special and self.rng.random() < 0.3 else self.rng.randint(lo, hi)
        return self.pick(sorted({lo, hi, *special}))


def x(n: int, sp: bool = False) -> str:
    """The register in a call: `sp` or `zr` name what 31 means."""
    if n == 31:
        return "sp" if sp else "zr"
    return f"x{n}"


def r(size: str, n: int, sp: bool = False) -> str:
    """The register in assembly text."""
    pre = "x" if size == "X" else "w"
    if n == 31:
        return pre + ("sp" if sp else "zr") if size == "W" else ("sp" if sp else "xzr")
    return f"{pre}{n}"


def fr(p: str, n: int) -> str:
    return f"{'s' if p == 'F32' else 'd'}{n}"


def sz_bits(size: str) -> int:
    return 64 if size == "X" else 32


class Row:
    def __init__(self, call: str, text: list[str]):
        self.call = call
        self.text = text


# Memory operands

EXTENDS = ["Uxtw", "Lsl", "Sxtw", "Sxtx"]


def shift_of(width: str) -> int:
    return {"B1": 0, "B2": 1, "B4": 2, "B8": 3, "B16": 4}[width]


def mem(c: Ctx, width: str, pairs: str | None = None):
    """(call, text) of a memory operand valid for `width`; `pairs` names a pair instruction (smaller offsets)."""
    s = 1 << shift_of(width)
    kind = c.pick(["off", "off", "off", "idx", "pre", "post"] if pairs is None else ["off", "off", "pre", "post"])
    base = c.reg()
    if kind == "off":
        if pairs is not None:
            lim = 64 * s
            disp = c.num(-lim, lim - s, [0, s, -s, 2 * s, 8 * s])
            disp -= disp % s
            disp = max(-lim, min(lim - s, disp))
        else:
            disp = c.pick(
                [0, s, 2 * s, 7 * s, 4095 * s, 4094 * s, 256 * s, 255 * s, -1, -s, -256, 255, -255, 1, 3, 17, 4096 * s - s]
            )
            if disp > 255 and disp % s:
                disp = 0
            if disp < 0 and disp < -256:
                disp = -256
        text = f"[{x(base, True)}]" if disp == 0 else f"[{x(base, True)}, #{disp}]"
        return f"off({x(base, True)},{disp})", text
    if kind == "idx":
        index = c.reg()
        ext = c.pick(EXTENDS)
        scaled = c.pick([False, True])
        shift = shift_of(width) if scaled else 0
        ireg = f"w{index}" if ext in ("Uxtw", "Sxtw") else f"x{index}"
        if index == 31:
            ireg = "wzr" if ext in ("Uxtw", "Sxtw") else "xzr"
        return (
            f"idx({x(base, True)},{x(index)},{ext},{'true' if scaled else 'false'})",
            f"[{x(base, True)}, {ireg}, {ext.lower()} #{shift}]",
        )
    if pairs is not None:
        lim = 64 * s
        disp = c.num(-lim, lim - s, [0, s, -s, 8 * s])
        disp -= disp % s
        disp = max(-lim, min(lim - s, disp))
    else:
        disp = c.pick([-256, -1, -8, 0, 1, 8, 16, 255])
    call = f"{kind}({x(base, True)},{disp})"
    if kind == "pre":
        return call, f"[{x(base, True)}, #{disp}]!"
    return call, f"[{x(base, True)}], #{disp}"


def writes_back(call: str) -> bool:
    return call.startswith(("pre(", "post("))


def base_of(call: str) -> int:
    inner = call[call.index("(") + 1 :].split(",")[0]
    return 31 if inner == "sp" else int(inner[1:])


# Methods: each builds one Row from a Ctx

M = {}


def method(f):
    M[f.__name__] = f
    return f


@method
def mov_rr(c):
    s = c.pick(["X", "W"])
    d, a = c.reg(), c.reg()
    return Row(f"mov_rr({s}, {x(d, True)}, {x(a, True)})", [f"mov {r(s, d, True)}, {r(s, a, True)}"])


def mov_pieces(size: str, imm: int):
    count = 4 if size == "X" else 2
    hw = [(imm >> (16 * i)) & 0xFFFF for i in range(count)]
    zeros = hw.count(0)
    ones = hw.count(0xFFFF)
    invert = ones > zeros
    fill = 0xFFFF if invert else 0
    out = []
    for i, h in enumerate(hw):
        if h == fill:
            continue
        if not out:
            out.append(("movn" if invert else "movz", (~h & 0xFFFF) if invert else h, 16 * i))
        else:
            out.append(("movk", h, 16 * i))
    if not out:
        out.append(("movn" if invert else "movz", 0, 0))
    return out


X_IMMS = [
    0, 1, 0xFFFF, 0x10000, 0xFFFF0000, 0xFFFFFFFF, 0x1_0000_0000, 0x1234_0000_5678, 0xFFFF_FFFF_FFFF_0000,
    0xFFFF_FFFF_FFFF_1234, 0xFFFF_FFFF_FFFF_FFFF, 0x8000_0000_0000_0000, 0x1111_2222_3333_4444,
    0xFFFF_1234_FFFF_FFFF, 0xFFFF_1234_FFFF_5678, 0x0000_FFFF_0000_FFFF, 0x7FFF_FFFF_FFFF_FFFF, 0xFFFF_0000_FFFF_0000,
    0x0000_0000_FFFF_0000, 0xFFFF_FFFF_0000_FFFF, 0x1234_5678_9ABC_DEF0, 0xFFFF_FFFF_8000_0000, 0xFFFE_FFFF_FFFF_FFFF,
]
W_IMMS = [0, 1, 0xFFFF, 0x10000, 0xFFFF0000, 0xFFFFFFFF, 0x12345678, 0x80000000, 0xFFFF1234, 0x1234FFFF, 0xFFFE_FFFF, 0x7FFF_FFFF]


@method
def mov_imm(c):
    s = c.pick(["X", "W"])
    d = c.reg()
    imm = c.pick(X_IMMS if s == "X" else W_IMMS)
    text = []
    for op, imm16, shift in mov_pieces(s, imm):
        text.append(f"{op} {r(s, d)}, #{imm16}, lsl #{shift}")
    return Row(f"mov_imm({s}, {x(d)}, {imm:#x})", text)


def gname(width: str) -> str:
    return "X" if width == "B8" else "W"


def sub_of(width: str) -> str:
    return {"B1": "b", "B2": "h"}.get(width, "")


@method
def load(c):
    w = c.pick(["B1", "B2", "B4", "B8"])
    m, mt = mem(c, w)
    d = c.reg(avoid={base_of(m)} if writes_back(m) and base_of(m) != 31 else ())
    return Row(f"load({w}, {x(d)}, {m})", [f"ldr{sub_of(w)} {r(gname(w), d)}, {mt}"])


@method
def store(c):
    w = c.pick(["B1", "B2", "B4", "B8"])
    m, mt = mem(c, w)
    d = c.reg(avoid={base_of(m)} if writes_back(m) and base_of(m) != 31 else ())
    return Row(f"store({w}, {x(d)}, {m})", [f"str{sub_of(w)} {r(gname(w), d)}, {mt}"])


@method
def load_signed(c):
    w = c.pick(["B1", "B2", "B4"])
    to = c.pick(["X", "W"]) if w != "B4" else "X"
    m, mt = mem(c, w)
    d = c.reg(avoid={base_of(m)} if writes_back(m) and base_of(m) != 31 else ())
    name = {"B1": "ldrsb", "B2": "ldrsh", "B4": "ldrsw"}[w]
    return Row(f"load_signed({w}, {to}, {x(d)}, {m})", [f"{name} {r(to, d)}, {mt}"])


def pair(c, name, load):
    s = c.pick(["X", "W"])
    w = "B8" if s == "X" else "B4"
    m, mt = mem(c, w, pairs=name)
    wb = {base_of(m)} if writes_back(m) and base_of(m) != 31 else set()
    a = c.reg(avoid=wb)
    b = c.reg(avoid=wb | ({a} if load else set()))
    return Row(f"{name}({s}, {x(a)}, {x(b)}, {m})", [f"{name} {r(s, a)}, {r(s, b)}, {mt}"])


@method
def ldp(c):
    return pair(c, "ldp", True)


@method
def stp(c):
    return pair(c, "stp", False)


def fwidth(w: str, n: int) -> str:
    return {"B1": "b", "B2": "h", "B4": "s", "B8": "d", "B16": "q"}[w] + str(n)


@method
def fload(c):
    w = c.pick(["B1", "B2", "B4", "B8", "B16"])
    m, mt = mem(c, w)
    d = c.reg()
    return Row(f"fload({w}, v{d}, {m})", [f"ldr {fwidth(w, d)}, {mt}"])


@method
def fstore(c):
    w = c.pick(["B1", "B2", "B4", "B8", "B16"])
    m, mt = mem(c, w)
    d = c.reg()
    return Row(f"fstore({w}, v{d}, {m})", [f"str {fwidth(w, d)}, {mt}"])


ADDSUB = {"Add": ("add", "adds"), "Sub": ("sub", "subs")}


@method
def add_sub_rr(c):
    op = c.pick(["Add", "Sub"])
    flags = c.pick([False, True])
    s = c.pick(["X", "W"])
    d, a, b = c.reg(), c.reg(), c.reg()
    name = ADDSUB[op][flags]
    return Row(
        f"add_sub_rr({op}, {str(flags).lower()}, {s}, {x(d, not flags)}, {x(a, True)}, {x(b)})",
        [f"{name} {r(s, d, not flags)}, {r(s, a, True)}, {r(s, b)}"],
    )


@method
def add_sub_rr_lsl(c):
    op = c.pick(["Add", "Sub"])
    flags = c.pick([False, True])
    s = c.pick(["X", "W"])
    d, a, b = c.reg(), c.reg(), c.reg()
    sh = c.num(0, sz_bits(s) - 1, [1, 3, 12, 31])
    name = ADDSUB[op][flags]
    return Row(
        f"add_sub_rr_lsl({op}, {str(flags).lower()}, {s}, {x(d)}, {x(a)}, {x(b)}, {sh})",
        [f"{name} {r(s, d)}, {r(s, a)}, {r(s, b)}, lsl #{sh}"],
    )


@method
def add_sub_ri(c):
    op = c.pick(["Add", "Sub"])
    flags = c.pick([False, True])
    s = c.pick(["X", "W"])
    d, a = c.reg(), c.reg()
    imm = c.num(0, 4095, [1, 0xFFF, 0x555, 0x800, 7])
    sh = c.pick([False, True])
    name = ADDSUB[op][flags]
    lsl = ", lsl #12" if sh else ""
    return Row(
        f"add_sub_ri({op}, {str(flags).lower()}, {s}, {x(d, not flags)}, {x(a, True)}, {imm}, {str(sh).lower()})",
        [f"{name} {r(s, d, not flags)}, {r(s, a, True)}, #{imm}{lsl}"],
    )


LOGIC = ["And", "Orr", "Eor", "Ands", "Bic", "Orn", "Eon", "Bics"]


@method
def logic_rr(c):
    op = c.pick(LOGIC)
    s = c.pick(["X", "W"])
    d, a, b = c.reg(), c.reg(), c.reg()
    return Row(f"logic_rr({op}, {s}, {x(d)}, {x(a)}, {x(b)})", [f"{op.lower()} {r(s, d)}, {r(s, a)}, {r(s, b)}"])


def bitmask_values(bits: int):
    """Every bitmask immediate of `bits` bits: runs of ones rotated, repeated at each element size."""
    seen = set()
    e = 2
    while e <= bits:
        for ones in range(1, e):
            run = (1 << ones) - 1
            for rot in range(e):
                pat = ((run << rot) | (run >> (e - rot))) & ((1 << e) - 1)
                v = 0
                for k in range(bits // e):
                    v |= pat << (k * e)
                seen.add(v)
        e *= 2
    return sorted(seen)


X_MASKS = bitmask_values(64)
W_MASKS = bitmask_values(32)


@method
def logic_ri(c):
    op = c.pick(["And", "Orr", "Eor", "Ands"])
    s = c.pick(["X", "W"])
    masks = X_MASKS if s == "X" else W_MASKS
    if c.rng is not None:
        imm = c.rng.choice(masks)
    else:
        picks = [1, 0xFF, 0xFFFF_FFFF, 0x5555_5555_5555_5555, 0x00FF_00FF_00FF_00FF, 0xF000_0000_0000_000F, 1 << 63,
                 0x7FFF_FFFF_FFFF_FFFF, 0xFFFF_FFFF_FFFF_FFFE, 0xFFFF_FFF0, 0x8000_0001, 0x3333_3333_3333_3333,
                 0x0000_FFFF_FFFF_0000, 0x1, 0xAAAA_AAAA_AAAA_AAAA, 0x0F0F_0F0F_0F0F_0F0F, 0x7FFF_FFFE, 0xC000_0003]
        imm = c.pick([p for p in picks if p in set(masks)])
    d, a = c.reg(), c.reg()
    sp = op != "Ands"
    return Row(
        f"logic_ri({op}, {s}, {x(d, sp)}, {x(a)}, {imm:#x})",
        [f"{op.lower()} {r(s, d, sp)}, {r(s, a)}, #{imm:#x}"],
    )


def three(name, with_size=True):
    def f(c):
        s = c.pick(["X", "W"])
        d, a, b = c.reg(), c.reg(), c.reg()
        return Row(f"{name}({s}, {x(d)}, {x(a)}, {x(b)})", [f"{name} {r(s, d)}, {r(s, a)}, {r(s, b)}"])

    f.__name__ = name
    return f


for _n in ("sdiv", "udiv"):
    M[_n] = three(_n)


def four(name):
    def f(c):
        s = c.pick(["X", "W"])
        d, a, b, acc = c.reg(), c.reg(), c.reg(), c.reg()
        return Row(
            f"{name}({s}, {x(d)}, {x(a)}, {x(b)}, {x(acc)})",
            [f"{name} {r(s, d)}, {r(s, a)}, {r(s, b)}, {r(s, acc)}"],
        )

    f.__name__ = name
    return f


for _n in ("madd", "msub"):
    M[_n] = four(_n)


def wide(name):
    def f(c):
        d, a, b = c.reg(), c.reg(), c.reg()
        return Row(f"{name}({x(d)}, {x(a)}, {x(b)})", [f"{name} {r('X', d)}, {r('X', a)}, {r('X', b)}"])

    f.__name__ = name
    return f


for _n in ("umulh", "smulh"):
    M[_n] = wide(_n)


@method
def shift_rr(c):
    op = c.pick(["Lsl", "Lsr", "Asr", "Ror"])
    s = c.pick(["X", "W"])
    d, a, b = c.reg(), c.reg(), c.reg()
    return Row(f"shift_rr({op}, {s}, {x(d)}, {x(a)}, {x(b)})", [f"{op.lower()} {r(s, d)}, {r(s, a)}, {r(s, b)}"])


@method
def shift_ri(c):
    op = c.pick(["Lsl", "Lsr", "Asr", "Ror"])
    s = c.pick(["X", "W"])
    d, a = c.reg(), c.reg()
    amount = c.num(0, sz_bits(s) - 1, [1, 7, 8, 15, 16, 31, 32])
    amount = min(amount, sz_bits(s) - 1)
    return Row(f"shift_ri({op}, {s}, {x(d)}, {x(a)}, {amount})", [f"{op.lower()} {r(s, d)}, {r(s, a)}, #{amount}"])


def bitfield(name):
    def f(c):
        s = c.pick(["X", "W"])
        d, a = c.reg(), c.reg()
        top = sz_bits(s) - 1
        immr = c.num(0, top, [1, 7, 15, 31])
        imms = c.num(0, top, [0, 7, 15, 31])
        immr, imms = min(immr, top), min(imms, top)
        return Row(f"{name}({s}, {x(d)}, {x(a)}, {immr}, {imms})", [f"{name} {r(s, d)}, {r(s, a)}, #{immr}, #{imms}"])

    f.__name__ = name
    return f


for _n in ("ubfm", "sbfm"):
    M[_n] = bitfield(_n)


@method
def extr(c):
    s = c.pick(["X", "W"])
    d, a, b = c.reg(), c.reg(), c.reg()
    lsb = min(c.num(0, sz_bits(s) - 1, [1, 8, 31, 32]), sz_bits(s) - 1)
    return Row(f"extr({s}, {x(d)}, {x(a)}, {x(b)}, {lsb})", [f"extr {r(s, d)}, {r(s, a)}, {r(s, b)}, #{lsb}"])


def two(name):
    def f(c):
        s = c.pick(["X", "W"])
        d, a = c.reg(), c.reg()
        return Row(f"{name}({s}, {x(d)}, {x(a)})", [f"{name} {r(s, d)}, {r(s, a)}"])

    f.__name__ = name
    return f


for _n in ("clz", "rbit", "rev", "rev16"):
    M[_n] = two(_n)


@method
def csel(c):
    s = c.pick(["X", "W"])
    cond = c.pick(range(16))
    d, a, b = c.reg(), c.reg(), c.reg()
    return Row(
        f"csel({s}, {cond_name(cond)}, {x(d)}, {x(a)}, {x(b)})",
        [f"csel {r(s, d)}, {r(s, a)}, {r(s, b)}, {CONDS[cond]}"],
    )


@method
def cset(c):
    s = c.pick(["X", "W"])
    cond = c.pick(range(14))
    d = c.reg()
    return Row(f"cset({s}, {cond_name(cond)}, {x(d)})", [f"cset {r(s, d)}, {CONDS[cond]}"])


# ----- branches: a label `delta` bytes from the instruction (padding is nops) ----------------


def with_label(delta: int, insn: str):
    """The text of an instruction at `delta` bytes from its label, with its nop padding."""
    label = ".L0_0"
    if delta > 0:
        return [insn.replace("@L", label)] + ["nop"] * (delta // 4 - 1) + [f"{label}:"]
    return [f"{label}:"] + ["nop"] * (-delta // 4) + [insn.replace("@L", label)]


DELTAS = [4, 8, 12, 16, 20, 24, 28, 32, 64, 100, 0, -4, -8, -12, -16, -20, -24, -32, -64, -100, 40, -40]


def delta_str(delta: int) -> str:
    return f"@{delta:+d}" if delta else "@0"


@method
def b(c):
    d = c.pick(DELTAS)
    return Row(f"b({delta_str(d)})", with_label(d, "b @L"))


@method
def bl(c):
    d = c.pick(DELTAS)
    return Row(f"bl({delta_str(d)})", with_label(d, "bl @L"))


@method
def b_sym(c):
    sym = c.pick(list(range(0, 24)) + [255, 65535, 100000]) if c.rng is None else c.rng.randrange(100000)
    return Row(f"b_sym(sym{sym})", [f"b sym{sym}"])


@method
def b_cond(c):
    cond = c.pick(range(16))
    d = c.pick(DELTAS)
    return Row(f"b_cond({cond_name(cond)}, {delta_str(d)})", with_label(d, f"b.{CONDS[cond]} @L"))


@method
def adr(c):
    reg = c.reg(avoid=(31,))
    d = c.pick(DELTAS)
    return Row(f"adr({x(reg)}, {delta_str(d)})", with_label(d, f"adr x{reg}, @L"))


def cb(name):
    def f(c):
        s = c.pick(["X", "W"])
        reg = c.reg()
        d = c.pick(DELTAS)
        return Row(f"{name}({s}, {x(reg)}, {delta_str(d)})", with_label(d, f"{name} {r(s, reg)}, @L"))

    f.__name__ = name
    return f


for _n in ("cbz", "cbnz"):
    M[_n] = cb(_n)


def tb(name):
    def f(c):
        reg = c.reg()
        bit = c.num(0, 63, [1, 31, 32, 33, 62])
        d = c.pick(DELTAS)
        s = "X" if bit >= 32 else "W"
        return Row(f"{name}({x(reg)}, {bit}, {delta_str(d)})", with_label(d, f"{name} {r(s, reg)}, #{bit}, @L"))

    f.__name__ = name
    return f


for _n in ("tbz", "tbnz"):
    M[_n] = tb(_n)


def indirect(name):
    def f(c):
        reg = c.reg()
        return Row(f"{name}({x(reg)})", [f"{name} x{reg}" if reg != 31 else f"{name} xzr"])

    f.__name__ = name
    return f


for _n in ("br", "blr"):
    M[_n] = indirect(_n)


@method
def bl_sym(c):
    sym = c.pick(list(range(0, 24)) + [255, 65535, 100000]) if c.rng is None else c.rng.randrange(100000)
    return Row(f"bl_sym(sym{sym})", [f"bl sym{sym}"])


@method
def ret(c):
    return Row("ret()", ["ret"])


ADDENDS = [0, 1, -1, 4, 16, -16, 4095, 4096, 0x7FFFFFFF, -0x80000000, 255, -256]


def plus(a: int) -> str:
    return "" if a == 0 else f"{a:+d}"


@method
def adrp_add_sym(c):
    d = c.reg(top=31)
    sym = c.num(0, 5000, [0, 3, 99])
    a = c.pick(ADDENDS)
    return Row(
        f"adrp_add_sym({x(d)}, sym{sym}, {a})",
        [f"adrp x{d}, sym{sym}{plus(a)}", f"add x{d}, x{d}, :lo12:sym{sym}{plus(a)}"],
    )


@method
def adrp_ldr_got(c):
    d = c.reg(top=31)
    sym = c.num(0, 5000, [0, 3, 99])
    return Row(
        f"adrp_ldr_got({x(d)}, sym{sym})",
        [f"adrp x{d}, :got:sym{sym}", f"ldr x{d}, [x{d}, :got_lo12:sym{sym}]"],
    )


@method
def sub_sp_patchable(c):
    size = c.pick([0, 1, 16, 4095, 4096, 4097, 0x12345, 0xFFF000, 0xFFFFFF, 0x800, 0xFFF, 0x1000, 0x7FFFFF, 240, 65536, 0xABCDE, 2, 100, 4094, 0x2000, 0x10000, 0xFFF001, 0x3FFF, 0x80000, 0xF00F0])
    hi, lo = size >> 12, size & 0xFFF
    return Row(f"sub_sp_patchable({size})", [f"sub sp, sp, #{hi}, lsl #12", f"sub sp, sp, #{lo}"])


# ----- scalar float ------------------------------------------------------------------------


def prec(c):
    return c.pick(["F32", "F64"])


@method
def fmov_rr(c):
    p = prec(c)
    d, a = c.reg(), c.reg()
    return Row(f"fmov_rr({p}, v{d}, v{a})", [f"fmov {fr(p, d)}, {fr(p, a)}"])


@method
def fmov_to_gpr(c):
    p = prec(c)
    d, a = c.reg(), c.reg()
    s = "W" if p == "F32" else "X"
    return Row(f"fmov_to_gpr({p}, {x(d)}, v{a})", [f"fmov {r(s, d)}, {fr(p, a)}"])


@method
def fmov_from_gpr(c):
    p = prec(c)
    d, a = c.reg(), c.reg()
    s = "W" if p == "F32" else "X"
    return Row(f"fmov_from_gpr({p}, v{d}, {x(a)})", [f"fmov {fr(p, d)}, {r(s, a)}"])


@method
def farith(c):
    op = c.pick(["Add", "Sub", "Mul", "Div", "Max", "Min"])
    p = prec(c)
    d, a, b2 = c.reg(), c.reg(), c.reg()
    return Row(f"farith({op}, {p}, v{d}, v{a}, v{b2})", [f"f{op.lower()} {fr(p, d)}, {fr(p, a)}, {fr(p, b2)}"])


def funary(name):
    def f(c):
        p = prec(c)
        d, a = c.reg(), c.reg()
        return Row(f"{name}({p}, v{d}, v{a})", [f"{name} {fr(p, d)}, {fr(p, a)}"])

    f.__name__ = name
    return f


for _n in ("fsqrt", "fneg", "fabs"):
    M[_n] = funary(_n)


@method
def frint(c):
    mode = c.pick(["N", "M", "P", "Z", "A", "X", "I"])
    p = prec(c)
    d, a = c.reg(), c.reg()
    return Row(f"frint({mode}, {p}, v{d}, v{a})", [f"frint{mode.lower()} {fr(p, d)}, {fr(p, a)}"])


@method
def fcmp(c):
    p = prec(c)
    a, b2 = c.reg(), c.reg()
    return Row(f"fcmp({p}, v{a}, v{b2})", [f"fcmp {fr(p, a)}, {fr(p, b2)}"])


@method
def fmadd(c):
    p = prec(c)
    d, a, b2, c2 = c.reg(), c.reg(), c.reg(), c.reg()
    return Row(f"fmadd({p}, v{d}, v{a}, v{b2}, v{c2})", [f"fmadd {fr(p, d)}, {fr(p, a)}, {fr(p, b2)}, {fr(p, c2)}"])


@method
def fcsel(c):
    p = prec(c)
    cond = c.pick(range(16))
    d, a, b2 = c.reg(), c.reg(), c.reg()
    return Row(
        f"fcsel({p}, {cond_name(cond)}, v{d}, v{a}, v{b2})",
        [f"fcsel {fr(p, d)}, {fr(p, a)}, {fr(p, b2)}, {CONDS[cond]}"],
    )


@method
def fcvt(c):
    p = prec(c)
    to = "F64" if p == "F32" else "F32"
    d, a = c.reg(), c.reg()
    return Row(f"fcvt({p}, v{d}, v{a})", [f"fcvt {fr(to, d)}, {fr(p, a)}"])


def int_to_f(name):
    def f(c):
        s = c.pick(["X", "W"])
        p = prec(c)
        d, a = c.reg(), c.reg()
        return Row(f"{name}({s}, {p}, v{d}, {x(a)})", [f"{name} {fr(p, d)}, {r(s, a)}"])

    f.__name__ = name
    return f


def f_to_int(name):
    def f(c):
        p = prec(c)
        s = c.pick(["X", "W"])
        d, a = c.reg(), c.reg()
        return Row(f"{name}({p}, {s}, {x(d)}, v{a})", [f"{name} {r(s, d)}, {fr(p, a)}"])

    f.__name__ = name
    return f


for _n in ("scvtf", "ucvtf"):
    M[_n] = int_to_f(_n)
for _n in ("fcvtzs", "fcvtzu"):
    M[_n] = f_to_int(_n)


# ----- atomics ------------------------------------------------------------------------------


def excl(name, kind):
    def f(c):
        w = c.pick(["B1", "B2", "B4", "B8"])
        base = c.reg()
        a = c.reg()
        sfx = sub_of(w)
        if kind == "load":
            return Row(f"{name}({w}, {x(a)}, {x(base, True)})", [f"{name}{sfx} {r(gname(w), a)}, [{x(base, True)}]"])
        if kind == "store":
            return Row(f"{name}({w}, {x(a)}, {x(base, True)})", [f"{name}{sfx} {r(gname(w), a)}, [{x(base, True)}]"])
        status = c.reg(avoid={a, base})
        return Row(
            f"{name}({w}, {x(status)}, {x(a)}, {x(base, True)})",
            [f"{name}{sfx} {r('W', status)}, {r(gname(w), a)}, [{x(base, True)}]"],
        )

    f.__name__ = name
    return f


for _n in ("ldxr", "ldaxr", "ldar"):
    M[_n] = excl(_n, "load")
M["stlr"] = excl("stlr", "store")
for _n in ("stxr", "stlxr"):
    M[_n] = excl(_n, "status")


@method
def dmb(c):
    k = c.pick(["Ish", "IshLd", "IshSt"])
    return Row(f"dmb({k})", [f"dmb {k.lower()}"])


@method
def yield_(c):
    return Row("yield_()", ["yield"])


@method
def isb(c):
    return Row("isb()", ["isb"])


@method
def mrs_cntvct(c):
    d = c.reg()
    return Row(f"mrs_cntvct({x(d)})", [f"mrs {r('X', d)}, cntvct_el0"])


@method
def brk(c):
    imm = c.pick([0, 1, 2, 3, 7, 8, 15, 16, 31, 32, 63, 64, 127, 128, 255, 256, 1000, 4095, 4096, 0x1234, 0x7FFF, 0x8000, 0xF000, 0xFFFE, 0xFFFF]) if c.rng is None else c.rng.randrange(65536)
    return Row(f"brk({imm})", [f"brk #{imm}"])


@method
def nop(c):
    return Row("nop()", ["nop"])


@method
def cnt_8b(c):
    d, a = c.reg(), c.reg()
    return Row(f"cnt_8b(v{d}, v{a})", [f"cnt v{d}.8b, v{a}.8b"])


@method
def addv_8b(c):
    d, a = c.reg(), c.reg()
    return Row(f"addv_8b(v{d}, v{a})", [f"addv b{d}, v{a}.8b"])


# Rows, assembling, writing


# The lane sizes in bytes each vector operation takes.
NEON = {
    **{op: [1, 2, 4, 8] for op in ("Add", "Sub", "CmEq", "CmGt", "CmGe", "CmHi", "CmHs", "Addp")},
    **{op: [1, 2, 4] for op in ("Mul", "SMin", "UMin", "SMax", "UMax")},
    **{op: [1] for op in ("And", "Orr", "Eor", "Bsl")},
    **{op: [4, 8] for op in ("FAdd", "FSub", "FMul", "FCmEq", "FCmGt", "FCmGe")},
}
ARRANGEMENT = {1: "16b", 2: "8h", 4: "4s", 8: "2d"}
ELEMENT = {1: "b", 2: "h", 4: "s", 8: "d"}


@method
def neon(c):
    op, lane = c.pick([(op, lane) for op, lanes in NEON.items() for lane in lanes])
    d, a, b = c.reg(), c.reg(), c.reg()
    s = ARRANGEMENT[lane]
    return Row(f"neon({op}, {lane}, v{d}, v{a}, v{b})", [f"{op.lower()} v{d}.{s}, v{a}.{s}, v{b}.{s}"])


@method
def neon_not(c):
    d, a = c.reg(), c.reg()
    return Row(f"neon_not(v{d}, v{a})", [f"mvn v{d}.16b, v{a}.16b"])


@method
def neon_dup(c):
    lane = c.pick([1, 2, 4, 8])
    d, a = c.reg(), c.reg()
    src = r("X" if lane == 8 else "W", a)
    return Row(f"neon_dup({lane}, v{d}, {x(a)})", [f"dup v{d}.{ARRANGEMENT[lane]}, {src}"])


@method
def neon_dup_lane(c):
    lane = c.pick([4, 8])
    d, a = c.reg(), c.reg()
    return Row(f"neon_dup_lane({lane}, v{d}, v{a})", [f"dup v{d}.{ARRANGEMENT[lane]}, v{a}.{ELEMENT[lane]}[0]"])


@method
def neon_umov_d(c):
    index = c.pick([0, 1])
    d, a = c.reg(), c.reg()
    return Row(f"neon_umov_d({x(d)}, v{a}, {index})", [f"mov {r('X', d)}, v{a}.d[{index}]"])


@method
def neon_ins_d(c):
    index = c.pick([0, 1])
    d, a = c.reg(), c.reg()
    return Row(f"neon_ins_d(v{d}, {index}, {x(a)})", [f"mov v{d}.d[{index}], {r('X', a)}"])


@method
def neon_tbl(c):
    d, t, i = c.reg(), c.reg(), c.reg()
    return Row(f"neon_tbl(v{d}, v{t}, v{i})", [f"tbl v{d}.16b, {{v{t}.16b}}, v{i}.16b"])


@method
def neon_sign_bytes(c):
    d, a = c.reg(), c.reg()
    return Row(f"neon_sign_bytes(v{d}, v{a})", [f"sshr v{d}.16b, v{a}.16b, #7"])


def fixture_rows():
    rows = []
    for name, f in M.items():
        probe = Ctx(0)
        f(probe)
        n = max(MIN_ROWS, min(MAX_ROWS, probe.total))
        if name in ("ret", "yield_", "isb", "nop"):
            n = 1
        if name == "dmb":
            n = 3
        seen = set()
        for i in range(n):
            row = f(Ctx(i))
            if row.call in seen:
                continue
            seen.add(row.call)
            rows.append(row)
    return rows


def sweep_rows(count: int, seed: int):
    rng = random.Random(seed)
    names = list(M)
    out = []
    for _ in range(count):
        name = rng.choice(names)
        out.append(M[name](Ctx(0, rng)))
    return out


def tool(name: str) -> str:
    path = Path(LLVM) / name
    if path.exists():
        return str(path)
    found = shutil.which(name)
    if found:
        return found
    sys.exit(f"missing {name}: install llvm (`apt-get install llvm-23` or llvm.sh 23); looked in {LLVM} and PATH")


def assemble(rows) -> list[bytes]:
    """Bytes of each row, from one `llvm-mc` object and the row symbols' addresses."""
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        src = tmp / "a.s"
        lines = [".text"]
        for i, row in enumerate(rows):
            lines.append(f"row{i}:")
            for t in row.text:
                lines.append(t.replace(".L0_", f".Lr{i}_") if t.startswith(".") or ".L0_" in t else t)
        src.write_text("\n".join(lines) + "\n", encoding="utf-8")
        obj = tmp / "a.o"
        subprocess.run(
            [tool("llvm-mc"), "-triple=aarch64", "-mattr=+neon,+fp-armv8,+sha2,+sha3", "-filetype=obj", "-o", str(obj), str(src)],
            check=True,
        )
        binary = tmp / "a.bin"
        subprocess.run([tool("llvm-objcopy"), "-O", "binary", "--only-section=.text", str(obj), str(binary)], check=True)
        nm = subprocess.run([tool("llvm-nm"), "-n", "--defined-only", str(obj)], check=True, capture_output=True, text=True, encoding="utf-8")
        addr = {}
        for line in nm.stdout.splitlines():
            parts = line.split()
            if len(parts) == 3 and parts[2].startswith("row"):
                addr[int(parts[2][3:])] = int(parts[0], 16)
        data = binary.read_bytes()
        out = []
        for i in range(len(rows)):
            end = addr[i + 1] if i + 1 in addr else len(data)
            out.append(data[addr[i] : end])
        return out


def render(rows, blobs) -> str:
    head = (
        "# Generated by tools/generators/asm_fixtures_a64.py with llvm-mc; do not edit.\n"
        "# method(args) = bytes | text\n"
    )
    lines = []
    for row, blob in zip(rows, blobs):
        lines.append(f"{row.call} = {blob.hex()} | {' ; '.join(row.text)}")
    return head + "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true", help="fail when the fixture is stale")
    ap.add_argument("--sweep", type=int, metavar="N", help="print N random rows")
    ap.add_argument("seed", nargs="?", type=int, default=1)
    args = ap.parse_args()
    if args.sweep:
        for row in sweep_rows(args.sweep, args.seed):
            print(f"{row.call} | {' ; '.join(row.text)}")
        return
    rows = fixture_rows()
    text = render(rows, assemble(rows))
    if args.check:
        if not FIXTURE.exists() or FIXTURE.read_text(encoding="utf-8") != text:
            sys.exit(f"{FIXTURE.relative_to(ROOT)} is stale: run tools/generators/asm_fixtures_a64.py")
        return
    FIXTURE.parent.mkdir(parents=True, exist_ok=True)
    FIXTURE.write_text(text, encoding="utf-8")
    print(f"wrote {len(rows)} rows to {FIXTURE.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
