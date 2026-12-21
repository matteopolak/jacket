#!/usr/bin/env python3
"""Write the expected values for the Extensions/Pack tests, computed without the module.

    python3 tools/conformance/pack/generate.py [--output FILE]

`jacket test` runs it before building the tests when one reads `pack-conformance/`. The
file goes to `target/pack-conformance/expected.jai` (the output directory) unless `--output` says
otherwise. Python standard library only. Three sources:

- Half floats: every one of the 65,536 half bit patterns decoded with `struct` format `e` (IEEE binary16),
  and float32 inputs encoded with the same format, which rounds to nearest, ties to even. The inputs are
  random float32 bit patterns plus, for adjacent halves (every one of the first thousand, then every 31st), the exact midpoint between them and the float32
  on either side of it, which are the ties and near-ties. Values that overflow become infinity as IEEE
  says; NaN is left to the tests, which check it is a NaN with the sign kept.
- R11G11B10F: the value of every 11-bit and 10-bit code from the format definition (5 exponent bits,
  bias 15, subnormals at exponent 0; Khronos Data Format Specification sections 10.2 and 10.3, which
  the Vulkan sections "Unsigned 11-Bit Floating-Point Numbers" and "Unsigned 10-Bit Floating-Point
  Numbers" refer to), and encodings of random values by exact rational arithmetic with round to
  nearest, ties to even. The conversion rules are those of EXT_packed_float sections 2.1.A and
  2.1.B: negatives (and negative infinity) give 0, positive infinity gives infinity, finite values
  above the largest are clamped to the largest (65024 and 64512), NaN is left to the tests. Vulkan's
  "Floating-Point Format Conversions" allows this clamping. Denormal inputs round to the nearest code.
- RGB9E5: the shared-exponent algorithm of EXT_texture_shared_exponent section 3.8.1 in exact
  rational arithmetic (NaN, negatives and negative infinity give 0, infinity clamps to 65408), for
  random triples with mixed magnitudes, float32 denormals and the clamp limits.

Inputs are random but fixed by a seed.
"""

import argparse
import math
import random
import struct
from fractions import Fraction
from pathlib import Path

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir


def f32_bits(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


def bits_f32(b):
    return struct.unpack("<f", struct.pack("<I", b))[0]


def half_encode(x):
    """The half bits of the float32 value `x` (not NaN), rounded to nearest even."""
    try:
        return struct.unpack("<H", struct.pack("<e", x))[0]
    except OverflowError:
        return 0xFC00 if math.copysign(1.0, x) < 0 else 0x7C00


def half_decode_bits(h):
    """The float32 bits of the half with the bits `h`, including the NaN payload."""
    sign = (h & 0x8000) << 16
    exponent = (h >> 10) & 31
    mantissa = h & 0x3FF
    if exponent == 31:
        return sign | 0x7F800000 | (mantissa << 13)
    value = struct.unpack("<e", struct.pack("<H", h))[0]
    return f32_bits(value)


def hex_lines(words, width, per_line):
    lines = []
    for i in range(0, len(words), per_line):
        lines.append(" ".join(f"{w:0{width}x}" for w in words[i : i + per_line]))
    return "\n".join(lines)


# ---- Unsigned small floats ----


def small_float_value(code, mantissa_bits):
    """The exact value of a finite unsigned float code with 5 exponent bits."""
    exponent = code >> mantissa_bits
    mantissa = code & ((1 << mantissa_bits) - 1)
    scale = Fraction(1, 1 << mantissa_bits)
    if exponent == 0:
        return Fraction(1, 1 << 14) * mantissa * scale
    return Fraction(2) ** (exponent - 15) * (1 + mantissa * scale)


def small_float_encode(x, mantissa_bits):
    """The code of the float32 `x` (not NaN) as EXT_packed_float defines it: negatives and negative
    infinity give 0, positive infinity gives infinity, a finite value above the largest is clamped to
    the largest finite code, and the rest round to nearest even."""
    infinity = 31 << mantissa_bits
    if x <= 0:
        return 0
    if math.isinf(x):
        return infinity
    v = Fraction(x)
    largest = small_float_value(infinity - 1, mantissa_bits)
    if v >= largest:
        return infinity - 1
    # Smallest unit and where each exponent's spacing changes.
    e = 0
    while e < 30 and v >= Fraction(2) ** (e + 1 - 15):
        e += 1
    if e == 0:
        step = Fraction(1, 1 << 14) / (1 << mantissa_bits)
    else:
        step = Fraction(2) ** (e - 15) / (1 << mantissa_bits)
    q = v / step
    n = math.floor(q)
    rest = q - n
    if rest > Fraction(1, 2) or (rest == Fraction(1, 2) and n % 2 == 1):
        n += 1
    if e == 0:
        code = n
    else:
        code = (e << mantissa_bits) + (n - (1 << mantissa_bits))
    return min(code, infinity - 1)


def float_literal(value):
    f = float(value)
    assert Fraction(f) == value
    return repr(f)


# ---- RGB9E5 ----

RGB9E5_B = 15
RGB9E5_N = 9
RGB9E5_MAX = Fraction((2**RGB9E5_N - 1) * 2 ** (31 - RGB9E5_B), 2**RGB9E5_N)  # 65408


def floor_log2(v):
    e = 0
    while v >= 2 ** (e + 1):
        e += 1
    while v < 2**e:
        e -= 1
    return e


def rgb9e5_encode(rgb):
    clamped = []
    for x in rgb:
        v = Fraction(x) if x > 0 and math.isfinite(x) else Fraction(RGB9E5_MAX if x > 0 else 0)
        clamped.append(min(v, RGB9E5_MAX))
    largest = max(clamped)
    exponent = (
        max(-RGB9E5_B - 1, floor_log2(largest) if largest > 0 else -RGB9E5_B - 1)
        + 1
        + RGB9E5_B
    )
    denominator = Fraction(2) ** (exponent - RGB9E5_B - RGB9E5_N)
    largest_mantissa = math.floor(largest / denominator + Fraction(1, 2))
    if largest_mantissa == 2**RGB9E5_N:
        denominator *= 2
        exponent += 1
    mantissas = [math.floor(v / denominator + Fraction(1, 2)) for v in clamped]
    assert all(0 <= m < 512 for m in mantissas) and 0 <= exponent < 32
    return mantissas[0] | (mantissas[1] << 9) | (mantissas[2] << 18) | (exponent << 27)


def rgb9e5_decode(word):
    exponent = word >> 27
    scale = Fraction(2) ** (exponent - RGB9E5_B - RGB9E5_N)
    return [
        (word & 0x1FF) * scale,
        ((word >> 9) & 0x1FF) * scale,
        ((word >> 18) & 0x1FF) * scale,
    ]


# ---- Samples ----


def random_float32(rng):
    """A random finite float32 with its exponent spread over the half range and beyond."""
    exponent = rng.randint(-30, 20)
    mantissa = rng.random() + 1
    sign = rng.choice([-1, 1])
    return struct.unpack("<f", struct.pack("<f", sign * mantissa * 2.0**exponent))[0]


def generate():
    rng = random.Random(0x9ACC)
    out = []
    out.append(
        "// Generated by tools/conformance/pack/generate.py; do not edit."
    )
    out.append(
        "// Expected values computed in Python independently of Extensions/Pack: half floats with the"
    )
    out.append(
        "// IEEE binary16 codec of `struct`, small unsigned floats and RGB9E5 in exact rational arithmetic"
    )
    out.append(
        "// following the format definitions. Tables are hexadecimal text, parsed by the tests."
    )
    out.append("")

    # Every half pattern decoded: the float32 bits.
    decoded = [half_decode_bits(h) for h in range(65536)]
    out.append(
        "// The float32 bits of the half with bits 0 to 65535, 8 hexadecimal digits each."
    )
    out.append("HALF_DECODED :: #string END")
    out.append(hex_lines(decoded, 8, 16))
    out.append("END;")
    out.append("")

    # float32 -> half: "float32-bits half-bits" pairs.
    cases = []
    for _ in range(6000):
        x = random_float32(rng)
        cases.append((f32_bits(x), half_encode(x)))
    # Raw random bit patterns, finite only.
    while len(cases) < 8000:
        b = rng.getrandbits(32)
        x = bits_f32(b)
        if math.isfinite(x):
            cases.append((b, half_encode(x)))
    # Adjacent half pairs: the midpoint (a tie) and a float32 either side of it.
    finite_positive = [h for h in range(0x7C00)]
    for h in finite_positive:
        if h > 1100 and h % 31 != 0 and h < 0x7B00:
            continue
        low = struct.unpack("<e", struct.pack("<H", h))[0]
        high = (
            struct.unpack("<e", struct.pack("<H", h + 1))[0]
            if h + 1 < 0x7C00
            else 131072.0
        )
        mid = (Fraction(low) + Fraction(high)) / 2
        assert mid == Fraction(float(mid))
        mb = f32_bits(float(mid))
        for b in (mb - 1, mb, mb + 1):
            for sign in (0, 0x80000000) if h % 5 == 0 else (0,):
                x = bits_f32(b | sign)
                cases.append((b | sign, half_encode(x)))
    for special in (
        0x00000000,
        0x80000000,
        0x7F800000,
        0xFF800000,
        0x00000001,
        0x007FFFFF,
        0x33000000,
        0x33000001,
        0x477FE000,
        0x477FEFFF,
        0x477FF000,
    ):
        cases.append((special, half_encode(bits_f32(special))))
    out.append(
        "// Pairs of a float32 bit pattern and the half bits it rounds to, 8 and 4 hexadecimal digits."
    )
    out.append("HALF_ENCODED :: #string END")
    lines = []
    for i in range(0, len(cases), 8):
        lines.append("  ".join(f"{b:08x} {h:04x}" for b, h in cases[i : i + 8]))
    out.append("\n".join(lines))
    out.append("END;")
    out.append("")

    # Small float decode tables.
    for name, bits in (("R11", 6), ("B10", 5)):
        out.append(
            f"// The value of every finite {name} code (exponent 31 is infinity and NaN and left out)."
        )
        out.append(f"{name}_VALUES :: float64.[")
        for code in range(31 << bits):
            out.append(f"    {float_literal(small_float_value(code, bits))},")
        out.append("];")
        out.append("")

    # Small float encode cases: float32 bits and the codes in R11 (6 mantissa bits) and B10 (5).
    out.append(
        "// float32 bit pattern, then the R11 code and the B10 code it rounds to."
    )
    out.append("Small_Float_Case :: struct {")
    out.append("    bits: u32;")
    out.append("    r11: u32;")
    out.append("    b10: u32;")
    out.append("}")
    out.append("")
    out.append("SMALL_FLOAT_CASES :: Small_Float_Case.[")
    values = []
    for _ in range(1500):
        values.append(random_float32(rng))
    # Ties: midpoints between adjacent codes, across both formats.
    for bits in (6, 5):
        for code in range(0, (31 << bits) - 1, 5):
            mid = (
                small_float_value(code, bits) + small_float_value(code + 1, bits)
            ) / 2
            f = float(mid)
            if Fraction(f) == mid:
                base = f32_bits(f)
                for b in (base - 1, base, base + 1):
                    values.append(bits_f32(b))
    for f in (
        0.0,
        -0.0,
        -1.0,
        65024.0,
        65039.0,
        65040.0,
        65041.0,
        64512.0,
        64767.0,
        64768.0,
        65519.0,
        65520.0,
        1e-9,
        1e30,
        3.4028235e38,
        math.inf,
        -math.inf,
        # Below the smallest normal, 2^-14: subnormal codes, the ties between them, and float32 denormals.
        2.0**-14,
        2.0**-15,
        2.0**-20,
        2.0**-21,
        2.0**-22,
        1.5 * 2.0**-20,
        1.5 * 2.0**-19,
        2.0**-19,
        2.0**-25,
        bits_f32(0x00000001),
        bits_f32(0x007FFFFF),
        bits_f32(0x00800000),
    ):
        values.append(f)
    for x in values:
        x = struct.unpack("<f", struct.pack("<f", x))[0]
        out.append(
            f"    .{{ 0x{f32_bits(x):08x}, {small_float_encode(x, 6)}, {small_float_encode(x, 5)} }},"
        )
    out.append("];")
    out.append("")

    # RGB9E5.
    out.append(
        "// Three float32 values, as bit patterns, and the RGB9E5 word they pack to."
    )
    out.append("Shared_Exponent_Case :: struct {")
    out.append("    r: u32;")
    out.append("    g: u32;")
    out.append("    b: u32;")
    out.append("    word: u32;")
    out.append("}")
    out.append("")
    out.append("SHARED_EXPONENT_CASES :: Shared_Exponent_Case.[")
    triples = []
    for _ in range(1500):
        a = abs(random_float32(rng))
        triples.append(tuple(a * rng.random() ** rng.choice([1, 3]) for _ in range(3)))
    for _ in range(500):
        triples.append(tuple(abs(random_float32(rng)) for _ in range(3)))
    # Rounding of the largest channel up to the next exponent, and the limits.
    for e in range(-16, 16):
        edge = 2.0**e * (2 - 2.0**-10)
        triples.append((edge, edge / 3, 0.0))
    triples.extend(
        [
            (0.0, 0.0, 0.0),
            (65408.0, 65408.0, 65408.0),
            (1e9, 1.0, 0.5),
            (-1.0, 2.0, -0.0),
            (1.0, 1.0, 1.0),
            (math.inf, 1.0, 0.5),
            (-math.inf, math.inf, -1.0),
            (bits_f32(0x00000001), bits_f32(0x007FFFFF), 0.0),
            (bits_f32(0x00000001), 2.0**-24, 2.0**-25),
            (2.0**-16, 2.0**-17, 2.0**-25),
            (65408.0, 65407.0, 65535.0),
            (65407.0, 65408.5, 3.4028235e38),
        ]
    )
    for t in triples:
        t = tuple(struct.unpack("<f", struct.pack("<f", x))[0] for x in t)
        word = rgb9e5_encode(t)
        out.append(
            f"    .{{ 0x{f32_bits(t[0]):08x}, 0x{f32_bits(t[1]):08x}, 0x{f32_bits(t[2]):08x}, 0x{word:08x} }},"
        )
    out.append("];")
    out.append("")

    # RGB9E5 decode: a spread of words with the value of each channel.
    out.append("// An RGB9E5 word and the three values it stands for.")
    out.append("Shared_Exponent_Value :: struct {")
    out.append("    word: u32;")
    out.append("    r: float64;")
    out.append("    g: float64;")
    out.append("    b: float64;")
    out.append("}")
    out.append("")
    out.append("SHARED_EXPONENT_VALUES :: Shared_Exponent_Value.[")
    for _ in range(300):
        word = rng.getrandbits(32)
        r, g, b = (float_literal(v) for v in rgb9e5_decode(word))
        out.append(f"    .{{ 0x{word:08x}, {r}, {g}, {b} }},")
    out.append("];")
    return "\n".join(out) + "\n"


def write(path=None):
    """Write the expected values to `path` (default: `pack-conformance/expected.jai` of the output directory)."""
    path = Path(path) if path else output_dir("pack-conformance", "expected.jai")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(generate(), newline="\n", encoding="utf-8")
    return path


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--output", type=Path, help="the file to write (default: target/pack-conformance/expected.jai)")
    print(write(parser.parse_args().output))


if __name__ == "__main__":
    main()
