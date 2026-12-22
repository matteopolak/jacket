#!/usr/bin/env python3
"""Write the Color reference tables: seeded sRGB colors with their converted values.

    python3 tools/conformance/color/generate.py [--output FILE]

The values come from a second implementation that shares no code with the module: the sRGB transfer
curve in 64-bit floats, the sRGB-to-XYZ matrix as exact fractions, the XYZ-to-LMS and LMS-to-Oklab
matrices of the CSS Color Level 4 sample code, and the HSL, HSV and WCAG formulas as written in their
specifications. Inputs are the 8 corner colors, the gray ramp and 300 colors from a fixed seed, so the
table only changes when this script does. `jacket test` runs it before building the tests that read
`color-conformance/`; the file goes to the output directory. Change SEED or COUNT to get other colors.
"""

from decimal import Decimal
from fractions import Fraction
import math
import random

import argparse
from pathlib import Path

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir
from generators import exact_math as em

SEED = 20240611
COUNT = 300

# CSS Color 4 conversions.js: linear sRGB to XYZ (D65), exact.
SRGB_TO_XYZ = [
    [Fraction(506752, 1228815), Fraction(87881, 245763), Fraction(12673, 70218)],
    [Fraction(87098, 409605), Fraction(175762, 245763), Fraction(12673, 175545)],
    [Fraction(7918, 409605), Fraction(87881, 737289), Fraction(1001167, 1053270)],
]

XYZ_TO_LMS = [
    [0.8190224379967030, 0.3619062600528904, -0.1288737815209879],
    [0.0329836539323885, 0.9292868615863434, 0.0361446663506424],
    [0.0481771893596242, 0.2642395317527308, 0.6335478284694309],
]

LMS_TO_OKLAB = [
    [0.2104542683093140, 0.7936177747023054, -0.0040720430116193],
    [1.9779985324311684, -2.4285922420485799, 0.4505937096174110],
    [0.0259040424655478, 0.7827717124575296, -0.8086757549230774],
]


def decode(byte):
    """sRGB byte to linear light, by the piecewise IEC 61966-2-1 definition."""
    value = byte / 255
    if value <= 0.04045:
        return value / 12.92
    return em.real_power((value + 0.055) / 1.055, 2.4)


def multiply(matrix, vector):
    return [sum(row[i] * vector[i] for i in range(3)) for row in matrix]


def cube_root(x):
    return em.cbrt(x)


def oklab(linear):
    xyz = [float(v) for v in multiply(SRGB_TO_XYZ, [Fraction(c) for c in linear])]
    lms = multiply(XYZ_TO_LMS, xyz)
    return multiply(LMS_TO_OKLAB, [cube_root(c) for c in lms])


def hue_of(r, g, b, high, delta):
    if delta == 0:
        return 0.0
    if high == r:
        hue = (g - b) / delta % 6
    elif high == g:
        hue = (b - r) / delta + 2
    else:
        hue = (r - g) / delta + 4
    return hue * 60 % 360


def hsl_hsv(r, g, b):
    high, low = max(r, g, b), min(r, g, b)
    delta = high - low
    hue = hue_of(r, g, b, high, delta)
    lightness = (high + low) / 2
    saturation_l = 0 if lightness in (0, 1) else (high - lightness) / min(lightness, 1 - lightness)
    saturation_v = 0 if high == 0 else delta / high
    return (hue, saturation_l, lightness), (hue, saturation_v, high)


def single(value):
    """`value` as decimal text with 8 significant digits, plenty for the tolerances of the tests."""
    return format(Decimal(f"{value:.8g}"), "f")


def row(r, g, b):
    linear = [decode(c) for c in (r, g, b)]
    lab = oklab(linear)
    chroma = em.hypot(lab[1], lab[2])
    hue = math.degrees(em.atan2(lab[2], lab[1])) % 360
    hsl, hsv = hsl_hsv(r / 255, g / 255, b / 255)
    luminance = 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
    contrast = 1.05 / (luminance + 0.05)
    values = [*linear, *lab, chroma, hue, *hsl, *hsv, luminance, contrast]
    return f".{{ {r}, {g}, {b}, " + ", ".join(single(v) for v in values) + " }"


def colors():
    found = [(r, g, b) for r in (0, 255) for g in (0, 255) for b in (0, 255)]
    found += [(v, v, v) for v in range(0, 256, 15)]
    rng = random.Random(SEED)
    found += [(rng.randrange(256), rng.randrange(256), rng.randrange(256)) for _ in range(COUNT)]
    return list(dict.fromkeys(found))


def write(path=None):
    """Write the table to `path` (default: `color-conformance/cases.jai` of the output directory)."""
    path = Path(path) if path else output_dir("color-conformance", "cases.jai")
    rows = "\n".join(f"    {row(*c)}," for c in colors())
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("// Written by tools/conformance/color/generate.py.\nGENERATED_CASES :: Generated_Case.[\n" + rows + "\n];\n", newline="\n", encoding="utf-8")
    return path


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--output", type=Path, help="the file to write (default: target/color-conformance/cases.jai)")
    print(write(parser.parse_args().output))


if __name__ == "__main__":
    main()
