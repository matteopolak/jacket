#!/usr/bin/env python3
"""Write the expected values for the Extensions/SIMD tests, computed without the module.

    python3 tools/conformance/stdlib/simd.py [--output FILE]

Every lane type (u8 to u64, s8 to s64, f32, f64) gets seeded input lanes: edge values (zero, one,
the extremes, all-ones, and for floats the signed zeros, infinities, NaN, subnormals and the largest
and smallest normals) paired in every combination, then random bit patterns. Integer results are
Python integer arithmetic reduced to the lane width, with the saturation bounds of Intel's
PADDSB/PADDUSB/PSUBSB/PSUBUSB. Float results are IEEE 754 binary32 and binary64: Python floats are
binary64, and a binary32 result is a binary64 result rounded once more, which is exact for
+, -, *, / and square root (the double rounding of a wider format with at least 2p + 2 bits is
innocuous). Comparisons are the IEEE ones, so NaN is unordered; `min` and `max` take the second
operand when the comparison fails, as Intel's MINPS and MAXPS do. Conversions truncate toward zero
or round to nearest even. Lookups follow Arm TBL and WebAssembly i8x16.swizzle, where an index of 16
or more gives 0. The file is Jai source: tables of bit patterns (`Lane_Data` is declared by
stdlib/Extensions/SIMD/tests/expected-values.jai) and the calls that check shuffles, conversions and lookups.

`jacket test` runs it before building the tests when one reads `simd-conformance/`, and the file
goes to `target/simd-conformance/expected.jai` (the output directory) unless `--output` says
otherwise. Nothing it writes is committed.
"""

import argparse
import math
import random
import struct
from pathlib import Path

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir

SEED = 20260514
LANES_PER_FIELD = 384
SHIFT_CASES = 8
INF = math.inf
NAN = math.nan


class Lane:
    """One lane type: how its bit patterns read as values and back."""

    def __init__(self, name, size, kind):
        self.name = name
        self.size = size
        self.kind = kind  # "u", "s" or "f"
        self.bits = size * 8
        self.mask = (1 << self.bits) - 1
        self.carrier = f"u{self.bits}"  # the unsigned type that holds the bit patterns
        self.max_lanes = 64 // size
        self.cases = LANES_PER_FIELD // self.max_lanes

    @property
    def is_float(self):
        return self.kind == "f"

    @property
    def signed(self):
        return self.kind in "sf"

    def value(self, pattern):
        if self.kind == "u":
            return pattern
        if self.kind == "s":
            return pattern - (1 << self.bits) if pattern >> (self.bits - 1) else pattern
        fmt = "<f" if self.size == 4 else "<d"
        return struct.unpack(fmt, pattern.to_bytes(self.size, "little"))[0]

    def rounded(self, x):
        """A float result rounded to this type's precision."""
        if self.size == 8 or math.isnan(x) or math.isinf(x):
            return x
        try:
            return struct.unpack("<f", struct.pack("<f", x))[0]
        except OverflowError:
            return math.copysign(INF, x)

    def pattern(self, x):
        if not self.is_float:
            return x & self.mask
        if math.isnan(x):
            return 0x7FC00000 if self.size == 4 else 0x7FF8000000000000
        x = self.rounded(x)
        fmt = "<f" if self.size == 4 else "<d"
        return int.from_bytes(struct.pack(fmt, x), "little")

    def is_nan(self, pattern):
        if not self.is_float:
            return False
        return math.isnan(self.value(pattern))

    def lo(self):
        return -(1 << (self.bits - 1)) if self.kind == "s" else 0

    def hi(self):
        return (1 << (self.bits - 1)) - 1 if self.kind == "s" else self.mask

    def edges(self):
        if self.is_float:
            if self.size == 4:
                biggest = struct.unpack("<f", (0x7F7FFFFF).to_bytes(4, "little"))[0]
                normal, subnormal = 2.0 ** -126, 2.0 ** -149
            else:
                biggest = 1.7976931348623157e308
                normal, subnormal = 2.0 ** -1022, 5e-324
            values = [0.0, -0.0, 1.0, -1.0, 0.5, -0.5, 1.5, 2.0, 2.5, -2.5, 3.0, 100.0, 0.001,
                      INF, -INF, NAN, biggest, -biggest, normal, subnormal, -subnormal]
            return [self.pattern(v) for v in values]
        top = 1 << (self.bits - 1)
        found = {0, 1, 2, 3, 7, self.mask, self.mask - 1, self.mask - 2, top, top + 1, top - 1,
                 top - 2, int("55" * self.size, 16), int("AA" * self.size, 16),
                 127, 128, 255, 256, 32767, 32768, 65535, 65536, (1 << 24) + 1, (1 << 53) + 1}
        return sorted(p & self.mask for p in found)

    def random_pattern(self, rng):
        roll = rng.random()
        if self.is_float and roll < 0.5:
            value = rng.choice([rng.uniform(-1000, 1000), rng.uniform(-1, 1), float(rng.randint(-50, 50)),
                                rng.uniform(-1e30, 1e30)])
            return self.pattern(value)
        if not self.is_float and roll < 0.2:
            return rng.randint(-20, 20) & self.mask
        return rng.getrandbits(self.bits)


LANES = [
    Lane("u8", 1, "u"), Lane("s8", 1, "s"), Lane("u16", 2, "u"), Lane("s16", 2, "s"),
    Lane("u32", 4, "u"), Lane("s32", 4, "s"), Lane("u64", 8, "u"), Lane("s64", 8, "s"),
    Lane("float32", 4, "f"), Lane("float64", 8, "f"),
]
SHORT = {"float32": "f32", "float64": "f64"}


def short(lane):
    return SHORT.get(lane.name, lane.name)


def hexes(patterns, _width=0):
    return ", ".join(f"0x{p:X}" for p in patterns)


def array(carrier, patterns, width):
    """A Jai array literal of bit patterns, wrapped to short lines."""
    chunks = [hexes(patterns[i:i + 16], width) for i in range(0, len(patterns), 16)]
    return f"{carrier}.[\n        " + ",\n        ".join(chunks) + ",\n    ]"


# ---- float helpers ----

def fdiv(a, b):
    if b == 0:
        if a == 0 or math.isnan(a):
            return NAN
        return math.copysign(INF, a) * math.copysign(1.0, b)
    return a / b


def fsqrt(a):
    if math.isnan(a) or a < 0:
        return NAN
    return math.sqrt(a)


def trunc_div(a, b):
    quotient = abs(a) // abs(b)
    return quotient if (a < 0) == (b < 0) else -quotient


# ---- one lane type ----

def shift_counts(lane):
    n = lane.bits
    return [0, 1, n // 2, n - 1, n, n + 1, 2 * n + 3, -1]


def case_lanes(lane, rng):
    """Inputs `a` and `b`, `cases` rows of `max_lanes` patterns: every pair of edge values first."""
    edges = lane.edges()
    width = lane.max_lanes
    count = len(edges)
    a_rows, b_rows = [], []

    for i in range(lane.cases):
        a_row, b_row = [], []
        for j in range(width):
            p = i * width + j
            if p < count * count:
                a_row.append(edges[p % count])
                b_row.append(edges[p // count])
            else:
                a_row.append(rng.choice(edges) if rng.random() < 0.25 else lane.random_pattern(rng))
                b_row.append(rng.choice(edges) if rng.random() < 0.25 else lane.random_pattern(rng))
        a_rows.append(a_row)
        b_rows.append(b_row)

    return a_rows, b_rows


def divisors(lane, a_rows, b_rows):
    """`b` with the lanes that would trap (zero, or the smallest integer over -1) replaced."""
    result = []
    for a_row, b_row in zip(a_rows, b_rows):
        row = []
        for a, b in zip(a_row, b_row):
            if not lane.is_float:
                if lane.value(b) == 0:
                    b = 3
                elif lane.kind == "s" and lane.value(b) == -1 and lane.value(a) == lane.lo():
                    b = 7
            row.append(b)
        result.append(row)
    return result


def lanewise(lane, a, b, divisor):
    """Every per-lane result for the lane patterns `a`, `b`; the keys are Lane_Data's field names."""
    x, y = lane.value(a), lane.value(b)
    out = {}
    if lane.is_float:
        r = lane.rounded
        out["sum"] = lane.pattern(r(x + y))
        out["difference"] = lane.pattern(r(x - y))
        out["product"] = lane.pattern(r(x * y))
        out["negated"] = lane.pattern(-x)
        out["quotient"] = lane.pattern(r(fdiv(x, lane.value(divisor))))
        out["minimum"] = a if x < y else b
        out["maximum"] = a if x > y else b
        out["absolute"] = lane.pattern(math.fabs(x))
        out["sqrt"] = lane.pattern(r(fsqrt(x)))
        return out
    m = lane.mask
    out["sum"] = (a + b) & m
    out["difference"] = (a - b) & m
    out["product"] = (x * y) & m
    out["negated"] = (-x) & m
    out["quotient"] = trunc_div(x, lane.value(divisor)) & m
    out["minimum"] = a if x < y else b
    out["maximum"] = a if x > y else b
    out["sat_add"] = lane.pattern(min(max(x + y, lane.lo()), lane.hi()))
    out["sat_sub"] = lane.pattern(min(max(x - y, lane.lo()), lane.hi()))
    out["bit_and"] = a & b
    out["bit_or"] = a | b
    out["bit_xor"] = a ^ b
    out["bit_not"] = ~a & m
    if lane.kind == "s":
        out["absolute"] = lane.pattern(abs(x))
    return out


def shifted(lane, a, count):
    n = count & (lane.bits - 1)
    x = lane.value(a)
    return (x << n) & lane.mask, lane.pattern(x >> n)


def compare(lane, op, a, b):
    x, y = lane.value(a), lane.value(b)
    return {"eq": x == y, "ne": x != y, "lt": x < y, "le": x <= y, "gt": x > y, "ge": x >= y}[op]


COMPARISONS = ["eq", "ne", "lt", "le", "gt", "ge"]


def reductions(lane, row):
    """add, min and max by the same sequential loops as the module; and, or, xor for integers."""
    low = high = row[0]
    total = 0.0 if lane.is_float else 0

    for p in row:
        total = lane.rounded(total + lane.value(p)) if lane.is_float else total + lane.value(p)
    add = lane.pattern(total)

    for p in row[1:]:
        if lane.value(p) < lane.value(low):
            low = p
        if lane.value(p) > lane.value(high):
            high = p

    out = {"red_add": add, "red_min": low, "red_max": high}

    if not lane.is_float:
        out["red_and"], out["red_or"], out["red_xor"] = lane.mask, 0, 0
        for p in row:
            out["red_and"] &= p
            out["red_or"] |= p
            out["red_xor"] ^= p
    return out


def widths(lane):
    n, found = 2, []
    while n <= lane.max_lanes:
        found.append(n)
        n *= 2
    return found


def lane_data(lane, rng):
    a_rows, b_rows = case_lanes(lane, rng)
    d_rows = divisors(lane, a_rows, b_rows)
    fields = {}

    def put(name, patterns):
        fields.setdefault(name, []).extend(patterns)

    for i in range(lane.cases):
        put("a", a_rows[i])
        put("b", b_rows[i])
        put("divisor", d_rows[i])
        results = [lanewise(lane, a, b, d) for a, b, d in zip(a_rows[i], b_rows[i], d_rows[i])]
        for key in results[0]:
            put(key, [r[key] for r in results])

    counts = shift_counts(lane)
    for count in counts if not lane.is_float else []:
        for i in range(min(SHIFT_CASES, lane.cases)):
            pairs = [shifted(lane, a, count) for a in a_rows[i]]
            put("shl", [p[0] for p in pairs])
            put("shr", [p[1] for p in pairs])

    cmp_bits, counts_true, firsts, lasts = [], [], [], []
    for op in COMPARISONS:
        for n in widths(lane):
            for i in range(lane.cases):
                cmp_bits.append(sum(1 << j for j in range(n) if compare(lane, op, a_rows[i][j], b_rows[i][j])))

    for n in widths(lane):
        for i in range(lane.cases):
            bits = [j for j in range(n) if compare(lane, "lt", a_rows[i][j], b_rows[i][j])]
            counts_true.append(len(bits))
            firsts.append(bits[0] if bits else -1)
            lasts.append(bits[-1] if bits else -1)
            for key, value in reductions(lane, a_rows[i][:n]).items():
                put(key, [value])

    selectors = []
    for i in range(lane.cases):
        pattern = rng.getrandbits(64)
        selectors.append(pattern)
        put("sel", [a_rows[i][j] if pattern >> j & 1 else b_rows[i][j] for j in range(lane.max_lanes)])

    return fields, counts, cmp_bits, counts_true, firsts, lasts, selectors


def emit_lane_data(lane, rng):
    fields, counts, cmp_bits, counts_true, firsts, lasts, selectors = lane_data(lane, rng)
    width = lane.bits // 4
    name = short(lane).upper()
    lines = [f"{name}_DATA :: Lane_Data({lane.name}, {lane.carrier}).{{"]
    lines.append(f"    cases = {lane.cases},")
    lines.append("    shift_counts = int.[" + ", ".join(str(c) for c in counts) + "],")
    for key, patterns in fields.items():
        lines.append(f"    {key} = {array(lane.carrier, patterns, width)},")
    lines.append(f"    cmp = {array('u64', cmp_bits, 16)},")
    lines.append(f"    sel_bits = {array('u64', selectors, 16)},")
    lines.append("    lt_count = int.[" + ", ".join(str(c) for c in counts_true) + "],")
    lines.append("    lt_first = int.[" + ", ".join(str(c) for c in firsts) + "],")
    lines.append("    lt_last = int.[" + ", ".join(str(c) for c in lasts) + "],")
    lines.append("};")
    return lines


# ---- conversions ----

def to_float(lane, n):
    """The integer `n` rounded to nearest even to this float type, exactly."""
    if lane.size == 8:
        return float(n)
    if n == 0:
        return 0.0
    sign, n = (-1.0, -n) if n < 0 else (1.0, n)
    extra = n.bit_length() - 24
    if extra > 0:
        keep, rest = n >> extra, n & ((1 << extra) - 1)
        half = 1 << (extra - 1)
        if rest > half or (rest == half and keep & 1):
            keep += 1
        n = keep << extra
    return sign * float(n)


def converted(src, dst, pattern):
    """The pattern of `dst` that converting `src`'s `pattern` gives, or None where that is undefined."""
    x = src.value(pattern)
    if dst.is_float:
        return dst.pattern(to_float(dst, x) if not src.is_float else dst.rounded(x))
    if src.is_float:
        if math.isnan(x) or math.isinf(x):
            return None
        t = math.trunc(x)
        return dst.pattern(t) if dst.lo() <= t <= dst.hi() else None
    return x & dst.mask


SAFE_FLOATS = [0.0, 1.9, -1.9, 100.5, -100.5, 0.25, 7.0, 126.75, -3.5]


def emit_conversions(rng):
    lines = ["verify_conversions :: () {"]
    rows = 6
    for src in LANES:
        edges = src.edges()
        for dst in LANES:
            sources, results = [], []
            for _ in range(rows * 8):
                for _attempt in range(50):
                    p = rng.choice(edges) if rng.random() < 0.5 else src.random_pattern(rng)
                    r = converted(src, dst, p)
                    if r is not None:
                        break
                else:
                    p = src.pattern(rng.choice(SAFE_FLOATS)) if src.is_float else 5
                    r = converted(src, dst, p)
                sources.append(p)
                results.append(r)
            lines.append(
                f'    check_convert({src.name}, {src.carrier}, {dst.name}, {dst.carrier}, '
                f'{array(src.carrier, sources, src.bits // 4)}, {array(dst.carrier, results, dst.bits // 4)}, '
                f'"{short(src)} to {short(dst)}");'
            )
    lines.append("}")
    return lines


# ---- shuffles ----

SHUFFLE_SHAPES = [("u8", 16), ("u16", 8), ("s32", 4), ("float32", 8), ("float64", 4), ("u64", 2), ("s16", 16)]


def emit_shuffles(rng):
    by_name = {lane.name: lane for lane in LANES}
    lines = ["verify_shuffles :: () {"]
    for name, n in SHUFFLE_SHAPES:
        lane = by_name[name]
        a = [lane.random_pattern(rng) for _ in range(n)]
        b = [lane.random_pattern(rng) for _ in range(n)]
        vector = f"Vector({lane.name}, {n})"
        load_a = f"from_bits({vector}, {array(lane.carrier, a, lane.bits // 4)})"
        load_b = f"from_bits({vector}, {array(lane.carrier, b, lane.bits // 4)})"
        for k in range(3):
            order = [rng.randrange(n) for _ in range(n)]
            want = [a[i] for i in order]
            lines.append(f'    same_bits(shuffle({load_a}, .[{", ".join(map(str, order))}]), {array(lane.carrier, want, lane.bits // 4)}, "shuffle {short(lane)}x{n} #{k}");')
        for k in range(3):
            order = [rng.randrange(2 * n) for _ in range(n)]
            want = [(a + b)[i] for i in order]
            lines.append(f'    same_bits(shuffle({load_a}, {load_b}, .[{", ".join(map(str, order))}]), {array(lane.carrier, want, lane.bits // 4)}, "two-input shuffle {short(lane)}x{n} #{k}");')
    lines.append("}")
    return lines


# ---- lookup and bit counts ----

def emit_lookup(rng):
    table = [rng.getrandbits(8) for _ in range(16)]
    indices = list(range(256)) + [rng.getrandbits(8) for _ in range(768)]
    want = [table[i] if i < 16 else 0 for i in indices]
    return [
        f"LOOKUP_TABLE :: {array('u8', table, 2)};",
        f"LOOKUP_INDICES :: {array('u8', indices, 2)};",
        f"LOOKUP_WANT :: {array('u8', want, 2)};",
    ]


def emit_bit_counts(rng):
    values = {0, 1, 2, 3, (1 << 64) - 1, 1 << 63, (1 << 63) - 1, 0x5555555555555555, 0xAAAAAAAAAAAAAAAA,
              0x00FF00FF00FF00FF, 0xF0F0F0F0F0F0F0F0, 0x8000000000000001}
    values.update(1 << k for k in range(64))
    values.update((1 << k) - 1 for k in range(1, 65))
    values.update(rng.getrandbits(rng.randint(1, 64)) for _ in range(160))
    values = sorted(values)
    return [
        f"BIT_VALUES :: {array('u64', values, 16)};",
        "BIT_POPCOUNT :: int.[" + ", ".join(str(v.bit_count()) for v in values) + "];",
        "BIT_LEADING :: int.[" + ", ".join(str(64 - v.bit_length()) for v in values) + "];",
        "BIT_TRAILING :: int.[" + ", ".join(str(64 if v == 0 else (v & -v).bit_length() - 1) for v in values) + "];",
    ]


def generate():
    rng = random.Random(SEED)
    lines = ["// Generated by tools/conformance/stdlib/simd.py."]
    for lane in LANES:
        lines += emit_lane_data(lane, rng)
    lines += emit_conversions(rng)
    lines += emit_shuffles(rng)
    lines += emit_lookup(rng)
    lines += emit_bit_counts(rng)
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[1])
    parser.add_argument("--output", type=Path, help="the file to write (default: target/simd-conformance/expected.jai)")
    path = parser.parse_args().output or output_dir("simd-conformance", "expected.jai")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(generate(), newline="\n", encoding="utf-8")
    print(path)


if __name__ == "__main__":
    main()
