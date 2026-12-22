#!/usr/bin/env python3
"""Write the expected values for the Extensions/Linear tests, computed without the module.

    python3 tools/conformance/stdlib/linear.py [--output FILE]

Determinants, inverses and products of integer matrices are exact (`fractions.Fraction`). Rotations
come from products of single-axis rotation matrices and Hamilton products of single-axis
quaternions. Projections are solved from the depth each one must give at the near and far planes.
Slerp is `a * (conjugate(a) * b) ^ t`, with the power taken through the axis and angle. Inputs come
from fixed seeds, so the output only changes when this script does.

`jacket test` runs it before building the tests when one reads `linear-conformance/`, and the
file goes to `target/linear-conformance/expected.jai` (the output directory) unless `--output` says
otherwise. Nothing it writes is committed.
"""

import argparse
import math
import random
from fractions import Fraction
from pathlib import Path

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from generators import exact_math
from repo_output import output_dir

ORDERS = ["XYZ", "XZY", "YXZ", "YZX", "ZXY", "ZYX"]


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


# ---- matrices as lists of rows ----

def identity(n):
    return [[Fraction(int(r == c)) for c in range(n)] for r in range(n)]


def multiply(a, b):
    n = len(a)
    return [[sum(a[r][k] * b[k][c] for k in range(n)) for c in range(n)] for r in range(n)]


def determinant(m):
    """By Gaussian elimination over fractions."""
    m = [row[:] for row in m]
    n, det = len(m), Fraction(1)
    for col in range(n):
        pivot = next((r for r in range(col, n) if m[r][col] != 0), None)
        if pivot is None:
            return Fraction(0)
        if pivot != col:
            m[col], m[pivot] = m[pivot], m[col]
            det = -det
        det *= m[col][col]
        for r in range(col + 1, n):
            factor = m[r][col] / m[col][col]
            m[r] = [m[r][c] - factor * m[col][c] for c in range(n)]
    return det


def inverse(m):
    """By Gauss-Jordan elimination over fractions."""
    n = len(m)
    work = [row[:] + identity(n)[r] for r, row in enumerate(m)]
    for col in range(n):
        pivot = next(r for r in range(col, n) if work[r][col] != 0)
        work[col], work[pivot] = work[pivot], work[col]
        scale = work[col][col]
        work[col] = [v / scale for v in work[col]]
        for r in range(n):
            if r != col and work[r][col] != 0:
                factor = work[r][col]
                work[r] = [work[r][c] - factor * work[col][c] for c in range(2 * n)]
    return [row[n:] for row in work]


def columns(m):
    """The elements of the row list `m` in column-major order."""
    n = len(m)
    return [m[r][c] for c in range(n) for r in range(n)]


def float_rows(m):
    return [[float(v) for v in row] for row in m]


def rotation_rows(axis, angle):
    """The 3x3 rotation about the coordinate axis `axis` (0 is X), counterclockwise."""
    c, s = exact_math.cos(angle), exact_math.sin(angle)
    if axis == 0:
        return [[1, 0, 0], [0, c, -s], [0, s, c]]
    if axis == 1:
        return [[c, 0, s], [0, 1, 0], [-s, 0, c]]
    return [[c, -s, 0], [s, c, 0], [0, 0, 1]]


def multiply_float(a, b):
    n, m, p = len(a), len(b), len(b[0])
    return [[sum(a[r][k] * b[k][c] for k in range(m)) for c in range(p)] for r in range(n)]


# ---- quaternions as (x, y, z, w) ----

def hamilton(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    # (aw + av)(bw + bv) = aw bw - av.bv + aw bv + bw av + av x bv
    vx = aw * bx + bw * ax + (ay * bz - az * by)
    vy = aw * by + bw * ay + (az * bx - ax * bz)
    vz = aw * bz + bw * az + (ax * by - ay * bx)
    return (vx, vy, vz, aw * bw - (ax * bx + ay * by + az * bz))


def axis_quaternion(axis, angle):
    q = [0.0, 0.0, 0.0, exact_math.cos(angle / 2)]
    q[axis] = exact_math.sin(angle / 2)
    return tuple(q)


def unit_vector(rng):
    while True:
        v = [rng.uniform(-1, 1) for _ in range(3)]
        size = math.sqrt(sum(x * x for x in v))
        if 0.1 < size <= 1:
            return [x / size for x in v]


def quaternion_from_axis_angle(axis, angle):
    s = exact_math.sin(angle / 2)
    return (axis[0] * s, axis[1] * s, axis[2] * s, exact_math.cos(angle / 2))


def quaternion_power(q, t):
    """`q` (unit, w >= 0) raised to `t`: the same axis, `t` times the angle."""
    size = math.sqrt(q[0] ** 2 + q[1] ** 2 + q[2] ** 2)
    if size == 0:
        return (0.0, 0.0, 0.0, 1.0)
    angle = 2 * exact_math.atan2(size, q[3])
    axis = [v / size for v in q[:3]]
    return quaternion_from_axis_angle(axis, angle * t)


def slerp(a, b, t):
    relative = hamilton((-a[0], -a[1], -a[2], a[3]), b)
    if relative[3] < 0:
        relative = tuple(-v for v in relative)
    return hamilton(a, quaternion_power(relative, t))


# ---- projections, solved from what they must do ----

def solve_depth(point_near, point_far, depth_near, depth_far, w_sign):
    """`(scale, offset)` with clip z = scale * z + offset and w = w_sign * z, so that a point at
    view depth `point_near` (or `point_far`) lands at `depth_near` (or `depth_far`) after the divide."""
    # (scale * z + offset) / (w_sign * z) = depth  ->  scale * z + offset = depth * w_sign * z.
    a = [[point_near, 1], [point_far, 1]]
    b = [depth_near * w_sign * point_near, depth_far * w_sign * point_far]
    det = a[0][0] * a[1][1] - a[0][1] * a[1][0]
    scale = (b[0] * a[1][1] - a[0][1] * b[1]) / det
    offset = (a[0][0] * b[1] - b[0] * a[1][0]) / det
    return scale, offset


def perspective(fov, aspect, near, far, right_handed, depth_range):
    """The perspective matrix as column-major float64s."""
    w_sign = -1 if right_handed else 1
    focal = 1 / exact_math.tan(fov / 2)
    z_near, z_far = Fraction(w_sign * near), Fraction(w_sign * far)
    low, high = depth_range
    scale, offset = solve_depth(z_near, z_far, Fraction(low), Fraction(high), Fraction(w_sign))
    rows = [[focal / aspect, 0, 0, 0], [0, focal, 0, 0], [0, 0, float(scale), float(offset)], [0, 0, w_sign, 0]]
    return columns(rows)


def infinite_reverse(fov, aspect, near, right_handed):
    """Depth 1 at the near plane and 0 at infinity: z clip is constant and w = +-z."""
    w_sign = -1 if right_handed else 1
    focal = 1 / exact_math.tan(fov / 2)
    # offset / (w_sign * (w_sign * near)) = 1.
    rows = [[focal / aspect, 0, 0, 0], [0, focal, 0, 0], [0, 0, 0, near], [0, 0, w_sign, 0]]
    return columns(rows)


def orthographic(left, right, bottom, top, near, far, right_handed, depth_range):
    """Each axis an affine map of the box onto the clip cube: x and y onto -1..1, depth onto the range."""
    def fit(a, b, to_a, to_b):
        a, b, to_a, to_b = map(Fraction, (a, b, to_a, to_b))
        scale = (to_b - to_a) / (b - a)
        return float(scale), float(to_a - scale * a)

    sx, ox = fit(left, right, -1, 1)
    sy, oy = fit(bottom, top, -1, 1)
    sign = -1 if right_handed else 1
    sz, oz = fit(sign * near, sign * far, *depth_range)
    rows = [[sx, 0, 0, ox], [0, sy, 0, oy], [0, 0, sz, oz], [0, 0, 0, 1]]
    return columns(rows)


def generate():
    out = [
        "// Generated by tools/conformance/stdlib/linear.py; do not edit.",
        "// Expected values computed in Python independently of Extensions/Linear: exact fractions for",
        "// determinants, inverses and products, and float64 for rotations, projections and slerp.",
        "// Matrices are column-major, quaternions (x, y, z, w).",
        "",
    ]

    rng = random.Random(20261201)

    # Integer matrices: exact determinant, inverse and product.
    for n in (2, 3, 4):
        out.append(f"Matrix_Case{n} :: struct {{ a: [{n * n}] float64; b: [{n * n}] float64; product: [{n * n}] float64; determinant: float64; inverse: [{n * n}] float64; }}")
        out.append(f"MATRIX_CASES{n} :: Matrix_Case{n}.[")
        made = 0
        while made < 12:
            a = [[Fraction(rng.randint(-9, 9)) for _ in range(n)] for _ in range(n)]
            b = [[Fraction(rng.randint(-9, 9)) for _ in range(n)] for _ in range(n)]
            det = determinant(a)
            if det == 0:
                continue
            out.append(f"    .{{ {array(columns(a))}, {array(columns(b))}, {array(columns(multiply(a, b)))}, {number(det)}, {array(columns(inverse(a)))} }},")
            made += 1
        out.append("];")
        out.append("")

    # Euler angles: the matrix and quaternion of each order.
    out.append("Euler_Case :: struct { order: u8; angles: [3] float64; matrix: [9] float64; quaternion: [4] float64; }")
    out.append("EULER_CASES :: Euler_Case.[")
    axes = {"X": 0, "Y": 1, "Z": 2}
    for index, order in enumerate(ORDERS):
        for _ in range(8):
            # The middle angle stays away from +-pi/2, where the angles are not unique.
            angles = [rng.uniform(-3.0, 3.0), rng.uniform(-1.4, 1.4), rng.uniform(-3.0, 3.0)]
            matrix = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            q = (0.0, 0.0, 0.0, 1.0)
            for letter, angle in zip(order, angles):
                matrix = multiply_float(matrix, rotation_rows(axes[letter], angle))
                q = hamilton(q, axis_quaternion(axes[letter], angle))
            out.append(f"    .{{ {index}, {array(angles)}, {array(columns(matrix))}, {array(q)} }},")
    out.append("];")
    out.append("")

    # Slerp between random rotations.
    out.append("Slerp_Case :: struct { a: [4] float64; b: [4] float64; t: float64; expected: [4] float64; }")
    out.append("SLERP_CASES :: Slerp_Case.[")
    for _ in range(24):
        a = quaternion_from_axis_angle(unit_vector(rng), rng.uniform(0, 2 * math.pi))
        b = quaternion_from_axis_angle(unit_vector(rng), rng.uniform(0, 2 * math.pi))
        t = rng.uniform(0, 1)
        out.append(f"    .{{ {array(a)}, {array(b)}, {number(t)}, {array(slerp(a, b, t))} }},")
    out.append("];")
    out.append("")

    # Scale, rotation, translation: the 4x4 matrix T * R * S.
    out.append("Placement_Case :: struct { scale: [3] float64; rotation: [4] float64; translation: [3] float64; matrix: [16] float64; }")
    out.append("PLACEMENT_CASES :: Placement_Case.[")
    for _ in range(12):
        s = [rng.uniform(0.2, 4) for _ in range(3)]
        axis, angle = unit_vector(rng), rng.uniform(0, 2 * math.pi)
        q = quaternion_from_axis_angle(axis, angle)
        t = [rng.uniform(-10, 10) for _ in range(3)]
        # Rodrigues: R = I cos + (1 - cos) a a^T + sin [a]x.
        c, sn = exact_math.cos(angle), exact_math.sin(angle)
        x, y, z = axis
        cross = [[0, -z, y], [z, 0, -x], [-y, x, 0]]
        r = [[c * (i == j) + (1 - c) * axis[i] * axis[j] + sn * cross[i][j] for j in range(3)] for i in range(3)]
        rows = [[r[i][0] * s[0], r[i][1] * s[1], r[i][2] * s[2], t[i]] for i in range(3)] + [[0, 0, 0, 1]]
        out.append(f"    .{{ {array(s)}, {array(q)}, {array(t)}, {array(columns(rows))} }},")
    out.append("];")
    out.append("")

    # Projections.
    out.append("Projection_Case :: struct { fov: float64; aspect: float64; near: float64; far: float64;")
    out.append("    rh_zo: [16] float64; lh_zo: [16] float64; rh_no: [16] float64; lh_no: [16] float64;")
    out.append("    infinite_reverse_rh_zo: [16] float64; infinite_reverse_lh_zo: [16] float64; }")
    out.append("PROJECTION_CASES :: Projection_Case.[")
    for _ in range(8):
        fov, aspect = rng.uniform(0.3, 2.5), rng.uniform(0.5, 2.5)
        near = rng.uniform(0.01, 2)
        far = near + rng.uniform(1, 1000)
        matrices = [
            perspective(fov, aspect, near, far, True, (0, 1)),
            perspective(fov, aspect, near, far, False, (0, 1)),
            perspective(fov, aspect, near, far, True, (-1, 1)),
            perspective(fov, aspect, near, far, False, (-1, 1)),
            infinite_reverse(fov, aspect, near, True),
            infinite_reverse(fov, aspect, near, False),
        ]
        fields = ", ".join(array(m) for m in matrices)
        out.append(f"    .{{ {number(fov)}, {number(aspect)}, {number(near)}, {number(far)}, {fields} }},")
    out.append("];")
    out.append("")

    out.append("Orthographic_Case :: struct { left: float64; right: float64; bottom: float64; top: float64; near: float64; far: float64;")
    out.append("    rh_zo: [16] float64; lh_zo: [16] float64; rh_no: [16] float64; lh_no: [16] float64; }")
    out.append("ORTHOGRAPHIC_CASES :: Orthographic_Case.[")
    for _ in range(8):
        left = rng.uniform(-20, 0)
        right = left + rng.uniform(1, 40)
        bottom = rng.uniform(-20, 0)
        top = bottom + rng.uniform(1, 40)
        near = rng.uniform(-5, 5)
        far = near + rng.uniform(1, 500)
        box = (left, right, bottom, top, near, far)
        matrices = [
            orthographic(*box, True, (0, 1)),
            orthographic(*box, False, (0, 1)),
            orthographic(*box, True, (-1, 1)),
            orthographic(*box, False, (-1, 1)),
        ]
        out.append(f"    .{{ {', '.join(number(v) for v in box)}, {', '.join(array(m) for m in matrices)} }},")
    out.append("];")

    return "\n".join(out) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[1])
    parser.add_argument("--output", type=Path, help="the file to write (default: target/linear-conformance/expected.jai)")
    path = parser.parse_args().output or output_dir("linear-conformance", "expected.jai")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(generate(), newline="\n", encoding="utf-8")
    print(path)


if __name__ == "__main__":
    main()
