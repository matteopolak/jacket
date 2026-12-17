#!/usr/bin/env python3
"""Fetch the parse-number-fxx-test-data float corpus and write shortest-printing vectors for Basic.

They go to `target/float-conformance/`, where `stdlib/Basic/tests/float-conformance.jai` reads them.
`tools/portable/build_portable.py data` runs this too (the small files); `--full` adds the large ones.

The corpus is Nigel Tao's, at a pinned commit, Apache-2.0 (kept as `LICENSE`). A line has the
bits of the float16, float32 and float64 that the last field parses to. The small files (about 8 MB) are
always fetched and every line is tested; the large ones (about 230 MB, from double-conversion, Ryu and
fptest) come with `--full`, and the test reads every 64th line of them unless `JACKET_FLOAT_FULL=1`.

`shortest.txt` has one line per vector: `32` or `64`, the bits in hex, the digits of the shortest decimal that
reads back as the same float (closest to it when several have that length), and the exponent of its first digit.
The digits are worked out exactly here with `fractions` and, for float64, checked against Python's `repr`.

Example: PYTHONPATH=tools python3 tools/float_conformance/fetch.py [--full]
"""
from __future__ import annotations

import argparse
import random
import struct
from decimal import Decimal
from fractions import Fraction
from pathlib import Path

from repo_output import output_dir
from toolkit.download import pinned

COMMIT = "55d79b184b7d8fac2e143e89dc19b766ec4e54b8"
BASE = f"https://raw.githubusercontent.com/nigeltao/parse-number-fxx-test-data/{COMMIT}"
LICENSE = ("LICENSE", "c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4")
SMALL = {
    "exhaustive-float16.txt": "6ac73ebcc2425ec1d82ac28483891919f7a3595261b0d89facea6b9c03c0f6c7",
    "freetype-2-7.txt": "107ac506a0fb6af384b731019f83e184c27bd384364528ff18cd3720681eee66",
    "google-wuffs.txt": "7d648e3fadd7d75707743c1f091f5e005596aaae44d79b3fd9a960fa79d64605",
    "ibm-fpgen.txt": "a2bb29cfb648f9ebfe153fe03e3113ed682f7efed5950c56e167fc90fed1e835",
    "lemire-fast-double-parser.txt": "2f3c6e0afa2bb6d641595dcbb095cfb10466ab871cca261f495524ac90f095a6",
    "lemire-fast-float.txt": "f68aab81b870cffa4606d481f7b841e5dce567a44297fe55d9c79ea77e0fbe4b",
    "more-test-cases.txt": "ea87ec4945712ecad563ba8f728c015d4ae68bed92ab128a8b440b0abf168148",
    "tencent-rapidjson.txt": "227476db6faf338c0e62efbed51f79c1ddacc63e297fef1b284ea0e9648d3b7b",
}
LARGE = {
    "google-double-conversion.txt": "734ac4ea2034818681b76e50623da8fd6a5d66799378cf696b5f110cade5d087",
    "remyoudompheng-fptest-0.txt": "9eb7c06fd33084c8edee4c22b191752ecf9b51f3dcfe0bffa16a244aca9f2533",
    "remyoudompheng-fptest-1.txt": "cd4e15a09424575287a5f6cd5479ec098109ace7402611c126b0cb9addcdae36",
    "remyoudompheng-fptest-2.txt": "01cdab4298e0441de4ee6e52fa24dac765eaebaf74d8bb1ae4b8615f0c223a44",
    "remyoudompheng-fptest-3.txt": "a1c3bd437ad173b426c725f6bd982b07f722cb2f7a525685c3b8a2fed439614c",
    "ulfjack-ryu.txt": "5c54633e8301c6ba3e9b9b5c5f6f7e0884cd2311418f2da6f2f9864d274be86c",
}
# Exponent bits and mantissa bits of each width.
FORMATS = {32: (8, 23), 64: (11, 52)}


def value_of(bits: int, width: int) -> Fraction:
    """The exact value of a finite float of `width` bits."""
    exponent_bits, mantissa_bits = FORMATS[width]
    sign = -1 if bits >> (exponent_bits + mantissa_bits) else 1
    exponent = (bits >> mantissa_bits) & ((1 << exponent_bits) - 1)
    mantissa = bits & ((1 << mantissa_bits) - 1)
    bias = (1 << (exponent_bits - 1)) - 1
    if exponent == 0:
        return sign * Fraction(mantissa, 1 << mantissa_bits) * Fraction(2) ** (1 - bias)
    return sign * (1 + Fraction(mantissa, 1 << mantissa_bits)) * Fraction(2) ** (exponent - bias)


def first_digit_exponent(value: Fraction) -> int:
    """The `e` with `10**e <= value < 10**(e + 1)`, for a positive `value`."""
    # The digit counts of the numerator and denominator put the exponent within one of the answer.
    e = len(str(value.numerator)) - len(str(value.denominator))
    if Fraction(10) ** e > value:
        e -= 1
    if Fraction(10) ** (e + 1) <= value:
        e += 1
    return e


def shortest(bits: int, width: int) -> tuple[str, int]:
    """The digits and decimal exponent of the shortest decimal that reads back as `bits`, a positive finite float.

    Candidates of each length are the two decimals that surround the value; the one inside the rounding
    interval (its ends belong to it when the mantissa is even) and closest to the value wins.
    """
    exponent_bits, mantissa_bits = FORMATS[width]
    largest = ((1 << exponent_bits) - 1) << mantissa_bits
    mantissa = bits & ((1 << mantissa_bits) - 1)
    value = value_of(bits, width)
    # The neighbours; above the largest finite float the interval is as wide as below it.
    above = value_of(bits + 1, width) if bits + 1 < largest else value + (value - value_of(bits - 1, width))
    below = value_of(bits - 1, width)
    high = value + (above - value) / 2
    low = value - (value - below) / 2
    closed = mantissa % 2 == 0

    def inside(x: Fraction) -> bool:
        return low <= x <= high if closed else low < x < high

    e = first_digit_exponent(value)
    for digits in range(1, 20):
        scale = Fraction(10) ** (e - digits + 1)
        floor = (value / scale).__floor__()
        found = [n for n in (floor, floor + 1) if inside(n * scale)]
        if found:
            best = min(found, key=lambda n: (abs(n * scale - value), n % 2))
            text = str(best)
            exponent = e + len(text) - digits
            return text.rstrip("0") or "0", exponent
    raise AssertionError(bits)


def vectors() -> list[str]:
    """Edge cases and seeded random bit patterns, as lines of `shortest.txt`."""
    rng = random.Random(0x5EED)
    lines = []
    for width in (32, 64):
        exponent_bits, mantissa_bits = FORMATS[width]
        infinity = ((1 << exponent_bits) - 1) << mantissa_bits
        patterns = {1, 2, 3, (1 << mantissa_bits) - 1, 1 << mantissa_bits, (1 << mantissa_bits) + 1, infinity - 1, infinity - 2}
        for k in range(0, (1 << exponent_bits) - 1):
            patterns.update({k << mantissa_bits, (k << mantissa_bits) + 1, (k << mantissa_bits) - 1, (k << mantissa_bits) | ((1 << mantissa_bits) - 1)})
        patterns.update(rng.getrandbits(exponent_bits + mantissa_bits) for _ in range(3000))
        patterns.update((rng.randrange(1, (1 << exponent_bits) - 1) << mantissa_bits) | rng.getrandbits(mantissa_bits) for _ in range(3000))
        patterns.update(rng.getrandbits(mantissa_bits) for _ in range(300))
        for bits in sorted(p for p in patterns if 0 < p < infinity):
            digits, e = shortest(bits, width)
            if width == 64:
                reference = Decimal(repr(struct.unpack(">d", bits.to_bytes(8, "big"))[0]))
                _, ds, exp = reference.as_tuple()
                text = "".join(map(str, ds)).rstrip("0") or "0"
                assert (text, len(ds) + exp - 1) == (digits, e), (hex(bits), text, digits, e)
            lines.append(f"{width} {bits:x} {digits} {e}\n")
    return lines


def fetch(full: bool = False) -> Path:
    """Verify and copy the corpus files, and write `shortest.txt`."""
    target = output_dir("float-conformance")
    target.mkdir(parents=True, exist_ok=True)
    wanted = {LICENSE[0]: LICENSE[1], **SMALL, **(LARGE if full else {})}
    for name, digest in wanted.items():
        path = target / name
        folder = "" if name == "LICENSE" else "data/"
        source = pinned(f"{BASE}/{folder}{name}", digest, f"float-conformance/{COMMIT}/{name}", timeout=600)
        if not path.exists() or path.stat().st_size != source.stat().st_size:
            path.write_bytes(source.read_bytes())
    shortest_file = target / "shortest.txt"
    if not shortest_file.exists():
        shortest_file.write_text("".join(vectors()), encoding="ascii")
    return target


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--full", action="store_true", help="also fetch the large files")
    print(fetch(parser.parse_args().full))
