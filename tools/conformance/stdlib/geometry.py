#!/usr/bin/env python3
"""Write the expected values for the Extensions/Geometry tests, computed without the module.

    python3 tools/conformance/stdlib/geometry.py [--output FILE]

Seeded random scenes on a grid of quarter units, so float32 holds every input exactly. Whether a ray
meets a box, sphere or triangle, whether boxes, spheres and 2D segments overlap, and where, come from
exact `fractions.Fraction` arithmetic: slab intervals, the quadratic of a ray and a sphere (decided
without a square root), Moeller-Trumbore, squared distances to a box, and orientation signs. Only the
distance of a sphere hit takes a float64 square root. Inputs come from fixed seeds, so the output only
changes when this script does.

`jacket test` runs it before building the tests when one reads `geometry-conformance/`, and the
file goes to `target/geometry-conformance/expected.jai` (the output directory) unless `--output` says
otherwise. Nothing it writes is committed.
"""

import argparse
import math
import random
from fractions import Fraction
from pathlib import Path

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir

SEED = 20260101
COUNT = 160


def number(x):
    """`x` as a Jai float literal that reads back as the same float64."""
    x = float(x)
    if x == 0:
        return "0.0"
    text = repr(x)
    if "e" in text:
        mantissa, exponent = text.split("e")
        if "." not in mantissa:
            mantissa += ".0"
        return f"{mantissa}e{exponent}"
    return text if "." in text else text + ".0"


def array(values):
    return ".[" + ", ".join(number(v) for v in values) + "]"


def flag(value):
    return "true" if value else "false"


def quarter(rng, low, high):
    """A random multiple of 1/4 between `low` and `high`, as an exact fraction."""
    return Fraction(rng.randint(int(low * 4), int(high * 4)), 4)


def vector(rng, low, high, n=3):
    return [quarter(rng, low, high) for _ in range(n)]


def box(rng, n=3):
    lo = vector(rng, -4, 3, n)
    return lo, [c + Fraction(rng.randint(1, 12), 4) for c in lo]


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def sub(a, b):
    return [x - y for x, y in zip(a, b)]


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


# ---- the answers ----

def ray_box(o, d, lo, hi):
    """(hit, distance): the ray's slab interval clipped to t >= 0."""
    enter, leave = None, None
    for i in range(len(o)):
        if d[i] == 0:
            if o[i] < lo[i] or o[i] > hi[i]:
                return False, Fraction(0)
            continue
        t1, t2 = (lo[i] - o[i]) / d[i], (hi[i] - o[i]) / d[i]
        t1, t2 = min(t1, t2), max(t1, t2)
        enter = t1 if enter is None else max(enter, t1)
        leave = t2 if leave is None else min(leave, t2)
    if enter is not None and enter > leave:
        return False, Fraction(0)
    if leave is not None and leave < 0:
        return False, Fraction(0)
    return True, max(enter, Fraction(0)) if enter is not None else Fraction(0)


def ray_sphere(o, d, c, r):
    """(hit, distance) from the quadratic; the sign of the far root is decided exactly."""
    m = sub(o, c)
    a, b, cc = dot(d, d), dot(m, d), dot(m, m) - r * r
    if a == 0:
        return cc <= 0, 0.0
    disc = b * b - a * cc
    if disc < 0 or not (b <= 0 or cc <= 0):
        return False, 0.0
    if cc <= 0:
        return True, 0.0
    return True, (-float(b) - math.sqrt(float(disc))) / float(a)


def ray_triangle(o, d, a, b, c):
    """(hit, distance), Moeller-Trumbore over fractions, edges included."""
    e1, e2 = sub(b, a), sub(c, a)
    p = cross(d, e2)
    det = dot(e1, p)
    if det == 0:
        return False, Fraction(0)
    s = sub(o, a)
    u = dot(s, p) / det
    q = cross(s, e1)
    v = dot(d, q) / det
    t = dot(e2, q) / det
    if u < 0 or v < 0 or u + v > 1 or t < 0:
        return False, Fraction(0)
    return True, t


def boxes_overlap(alo, ahi, blo, bhi):
    return all(alo[i] <= bhi[i] and blo[i] <= ahi[i] for i in range(len(alo)))


def sphere_box(c, r, lo, hi):
    squared = sum(max(lo[i] - c[i], Fraction(0), c[i] - hi[i]) ** 2 for i in range(len(c)))
    return squared <= r * r


def orientation(a, b, c):
    value = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    return (value > 0) - (value < 0)


def on_segment(a, b, p):
    return all(min(a[i], b[i]) <= p[i] <= max(a[i], b[i]) for i in range(2))


def segments_meet(a1, b1, a2, b2):
    o1, o2 = orientation(a1, b1, a2), orientation(a1, b1, b2)
    o3, o4 = orientation(a2, b2, a1), orientation(a2, b2, b1)
    if o1 != o2 and o3 != o4:
        return True
    return ((o1 == 0 and on_segment(a1, b1, a2)) or (o2 == 0 and on_segment(a1, b1, b2))
            or (o3 == 0 and on_segment(a2, b2, a1)) or (o4 == 0 and on_segment(a2, b2, b1)))


# ---- the scenes ----

def direction(rng):
    while True:
        d = vector(rng, -2, 2)
        if rng.random() < 0.05 or any(d):
            return d


def generate():
    rng = random.Random(SEED)
    out = [
        "// Generated by tools/conformance/stdlib/geometry.py; do not edit.",
        "// Expected values computed in Python independently of Extensions/Geometry, in exact fractions.",
        "// Every input is a multiple of 1/4, so float32 holds it exactly. `distance` is 0 when `hit` is false.",
        "",
        "Ray_Box_Case :: struct {",
        "    origin: [3] float64;",
        "    direction: [3] float64;",
        "    low: [3] float64;",
        "    high: [3] float64;",
        "    hit: bool;",
        "    distance: float64;",
        "}",
        "",
        "RAY_BOX_CASES :: Ray_Box_Case.[",
    ]
    for _ in range(COUNT):
        lo, hi = box(rng)
        o, d = vector(rng, -6, 6), direction(rng)
        hit, t = ray_box(o, d, lo, hi)
        out.append(f"    .{{ {array(o)}, {array(d)}, {array(lo)}, {array(hi)}, {flag(hit)}, {number(t)} }},")
    out += ["];", "", "Ray_Sphere_Case :: struct {", "    origin: [3] float64;", "    direction: [3] float64;",
            "    center: [3] float64;", "    radius: float64;", "    hit: bool;", "    distance: float64;", "}", "",
            "RAY_SPHERE_CASES :: Ray_Sphere_Case.["]
    for _ in range(COUNT):
        o, d, c = vector(rng, -5, 5), direction(rng), vector(rng, -3, 3)
        r = Fraction(rng.randint(1, 12), 4)
        hit, t = ray_sphere(o, d, c, r)
        out.append(f"    .{{ {array(o)}, {array(d)}, {array(c)}, {number(r)}, {flag(hit)}, {number(t)} }},")
    out += ["];", "", "Ray_Triangle_Case :: struct {", "    origin: [3] float64;", "    direction: [3] float64;",
            "    a: [3] float64;", "    b: [3] float64;", "    c: [3] float64;", "    hit: bool;", "    distance: float64;", "}", "",
            "RAY_TRIANGLE_CASES :: Ray_Triangle_Case.["]
    for _ in range(COUNT):
        o, d = vector(rng, -5, 5), direction(rng)
        a, b, c = vector(rng, -3, 3), vector(rng, -3, 3), vector(rng, -3, 3)
        hit, t = ray_triangle(o, d, a, b, c)
        out.append(f"    .{{ {array(o)}, {array(d)}, {array(a)}, {array(b)}, {array(c)}, {flag(hit)}, {number(t)} }},")
    out += ["];", "", "Box_Box_Case :: struct {", "    a_low: [3] float64;", "    a_high: [3] float64;",
            "    b_low: [3] float64;", "    b_high: [3] float64;", "    overlap: bool;", "}", "", "BOX_BOX_CASES :: Box_Box_Case.["]
    for _ in range(COUNT):
        alo, ahi = box(rng)
        blo, bhi = box(rng)
        out.append(f"    .{{ {array(alo)}, {array(ahi)}, {array(blo)}, {array(bhi)}, {flag(boxes_overlap(alo, ahi, blo, bhi))} }},")
    out += ["];", "", "Sphere_Box_Case :: struct {", "    center: [3] float64;", "    radius: float64;",
            "    low: [3] float64;", "    high: [3] float64;", "    overlap: bool;", "}", "", "SPHERE_BOX_CASES :: Sphere_Box_Case.["]
    for _ in range(COUNT):
        c, lo_hi = vector(rng, -4, 4), box(rng)
        r = Fraction(rng.randint(1, 12), 4)
        out.append(f"    .{{ {array(c)}, {number(r)}, {array(lo_hi[0])}, {array(lo_hi[1])}, {flag(sphere_box(c, r, *lo_hi))} }},")
    out += ["];", "", "Segment_Case_2D :: struct {", "    a1: [2] float64;", "    b1: [2] float64;",
            "    a2: [2] float64;", "    b2: [2] float64;", "    meet: bool;", "}", "", "SEGMENT_CASES_2D :: Segment_Case_2D.["]
    for _ in range(COUNT):
        a1, b1, a2, b2 = (vector(rng, -3, 3, 2) for _ in range(4))
        out.append(f"    .{{ {array(a1)}, {array(b1)}, {array(a2)}, {array(b2)}, {flag(segments_meet(a1, b1, a2, b2))} }},")
    out += ["];", ""]
    return "\n".join(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[1])
    parser.add_argument("--output", type=Path, help="the file to write (default: target/geometry-conformance/expected.jai)")
    path = parser.parse_args().output or output_dir("geometry-conformance", "expected.jai")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(generate(), newline="\n", encoding="utf-8")
    print(path)


if __name__ == "__main__":
    main()
