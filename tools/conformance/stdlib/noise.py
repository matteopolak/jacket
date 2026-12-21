#!/usr/bin/env python3
"""Write the expected values for the Extensions/Noise tests, computed without the module.

    python3 tools/conformance/stdlib/noise.py [--output FILE]

Three sources, all in float64 with the Python standard library only:

- Ken Perlin's improved noise, implemented here from the method described in his paper "Improving
  Noise" (SIGGRAPH 2002, https://mrl.cs.nyu.edu/~perlin/paper445.pdf): the fade curve
  6t^5 - 15t^4 + 10t^3, the 12 edge-midpoint gradients (padded to 16), corners hashed through a
  permutation of 0 to 255, eight dot products blended by the fade weights. It is written from the
  description in the paper, not ported from the Java listing on Ken Perlin's web page, which carries a
  copyright notice and no license. The paper does not print a permutation; seed 0 uses the 256 numbers listed in
  that reference implementation (data only); the order of the four repeated gradients is not stated in the paper and is the module's.
  The 2D form is the 3D form at z = 0. The module's gradient noise with seed 0 must give the same values;
  the check value for (3.14, 42, 7) is what this implementation computes.
- OpenSimplex2 by KdotJPG (CC0, https://github.com/KdotJPG/OpenSimplex2): `noise2`, `noise3_Classic`
  and `noise4_Classic` of the shuffled-table revision (OpenSimplex2F), with its seeded shuffle, and the
  orientation transforms (`noise2_ImproveX`, `noise3_ImproveXY` and `_ImproveXZ`, the four
  `noise4_Improve*` forms) as given in the current published source. The gradient tables are the ones
  in `stdlib/Extensions/Noise/simplex_gradients.jai`. Each orientation is checked to be the skew of the
  classic orientation composed with a rotation, and its values use this module's table lookups, so they
  are not claimed to equal any one revision's output.
- The module's own definitions where there is no published reference: seeded gradient noise, 1D and
  4D gradient noise, value noise, 1D simplex noise, 6D and 8D simplex noise (for tiled simplex noise),
  cellular noise in 2D to 4D, and the integer hash. Each is written out again here from the definition
  in the module header, and for seed 0 the 2D and 3D gradient noise is checked against the reference
  port before anything is written.

Sample points are random but fixed by a seed and rounded to float32, so the module and this script
see the same inputs.

`jacket test` runs it before building the tests when one reads `noise-conformance/`, and the
file goes to `target/noise-conformance/expected.jai` (the output directory) unless `--output` says
otherwise. Nothing it writes is committed.
"""

import argparse
import math
import random
import re
import struct
from pathlib import Path

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from generators import exact_math
from repo_output import output_dir
from toolkit.repo import ROOT

M32 = 0xFFFFFFFF
M64 = 0xFFFFFFFFFFFFFFFF


def f32(x):
    """`x` rounded to float32."""
    return struct.unpack("<f", struct.pack("<f", x))[0]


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


def floor_int(x):
    return math.floor(x)


# ---- Improved noise, written from the description in Ken Perlin's "Improving Noise" ----
#
# SIGGRAPH 2002 (https://mrl.cs.nyu.edu/~perlin/paper445.pdf). This is an implementation of the method the
# paper describes, written here from scratch and not a port of any listing: a lattice of unit cubes, a
# direction at every corner picked by hashing the corner's integer coordinates through a permutation of 0
# to 255, the dot product of that direction with the offset from the corner to the sample, and the
# eight dot products blended with the weights of the fade curve 6t^5 - 15t^4 + 10t^3 along each axis.
# The directions are the 12 vectors from the center of a cube to the midpoints of its edges, padded to 16
# by repeating four of them so the hash needs no modulo. The paper prints no permutation; the table below is
# the 256 numbers listed in Perlin's reference implementation, used as data. The paper does not say in which order the
# four repeats fall, so GRADIENTS[12:16] takes the order the module uses.

PERMUTE = [
    151, 160, 137, 91, 90, 15, 131, 13, 201, 95, 96, 53, 194, 233, 7, 225, 140, 36, 103, 30, 69, 142, 8, 99, 37, 240,
    21, 10, 23, 190, 6, 148, 247, 120, 234, 75, 0, 26, 197, 62, 94, 252, 219, 203, 117, 35, 11, 32, 57, 177, 33, 88,
    237, 149, 56, 87, 174, 20, 125, 136, 171, 168, 68, 175, 74, 165, 71, 134, 139, 48, 27, 166, 77, 146, 158, 231, 83,
    111, 229, 122, 60, 211, 133, 230, 220, 105, 92, 41, 55, 46, 245, 40, 244, 102, 143, 54, 65, 25, 63, 161, 1, 216,
    80, 73, 209, 76, 132, 187, 208, 89, 18, 169, 200, 196, 135, 130, 116, 188, 159, 86, 164, 100, 109, 198, 173, 186,
    3, 64, 52, 217, 226, 250, 124, 123, 5, 202, 38, 147, 118, 126, 255, 82, 85, 212, 207, 206, 59, 227, 47, 16, 58, 17,
    182, 189, 28, 42, 223, 183, 170, 213, 119, 248, 152, 2, 44, 154, 163, 70, 221, 153, 101, 155, 167, 43, 172, 9, 129,
    22, 39, 253, 19, 98, 108, 110, 79, 113, 224, 232, 178, 185, 112, 104, 218, 246, 97, 228, 251, 34, 242, 193, 238,
    210, 144, 12, 191, 179, 162, 241, 81, 51, 145, 235, 249, 14, 239, 107, 49, 192, 214, 31, 181, 199, 106, 157, 184,
    84, 204, 176, 115, 121, 50, 45, 127, 4, 150, 254, 138, 236, 205, 93, 222, 114, 67, 29, 24, 72, 243, 141, 128, 195,
    78, 66, 215, 61, 156, 180,
]


def p_fade(t):
    return 6 * exact_math.power(t, 5) - 15 * exact_math.power(t, 4) + 10 * exact_math.power(t, 3)


def p_lerp(t, a, b):
    return a + t * (b - a)


# The 12 edge-midpoint directions, then four repeated.
GRADIENTS = [
    (1, 1, 0), (-1, 1, 0), (1, -1, 0), (-1, -1, 0),
    (1, 0, 1), (-1, 0, 1), (1, 0, -1), (-1, 0, -1),
    (0, 1, 1), (0, -1, 1), (0, 1, -1), (0, -1, -1),
    (1, 1, 0), (0, -1, 1), (-1, 1, 0), (0, -1, -1),
]


def p_grad(hash_code, x, y, z):
    gx, gy, gz = GRADIENTS[hash_code & 15]
    return gx * x + gy * y + gz * z


def perlin_reference_3d(x, y, z):
    """Improved noise at (x, y, z) with the permutation PERMUTE."""
    cell = [floor_int(x), floor_int(y), floor_int(z)]
    frac = [x - cell[0], y - cell[1], z - cell[2]]
    fades = [p_fade(f) for f in frac]
    total = 0.0
    for corner in range(8):
        step = [(corner >> axis) & 1 for axis in range(3)]
        # Hash the corner's coordinates through the permutation, one coordinate after another.
        h = 0
        for axis in range(3):
            h = PERMUTE[(h + ((cell[axis] + step[axis]) & 255)) & 255]
        weight = 1.0
        for axis in range(3):
            weight *= fades[axis] if step[axis] else 1.0 - fades[axis]
        total += weight * p_grad(h, frac[0] - step[0], frac[1] - step[1], frac[2] - step[2])
    return total


def perlin_reference_2d(x, y):
    """The plane z = 0 of the 3D form."""
    return perlin_reference_3d(x, y, 0.0)


# ---- The module's seeded gradient noise, written again from its definition ----

def fmix32(h):
    h &= M32
    h ^= h >> 16
    h = (h * 0x85EBCA6B) & M32
    h ^= h >> 13
    h = (h * 0xC2B2AE35) & M32
    h ^= h >> 16
    return h


def scrambles(seed):
    s = fmix32(seed)
    return [s & 255, (s >> 8) & 255, (s >> 16) & 255, s >> 24], fmix32((seed * 0x9E3779B1) & M32) & 255


def step(previous, coordinate, scramble):
    return PERMUTE[(previous + ((coordinate & M32) ^ scramble)) & 255]


def split(x):
    floored = math.floor(x)
    return floored, x - floored


def wrap(cell, period):
    return cell if period <= 0 else cell % period


def grad3(hash_code, twist, x, y, z):
    return p_grad(hash_code ^ twist, x, y, z)


def grad4(hash_code, twist, x, y, z, w):
    g = (hash_code ^ twist) & 31
    skipped = g >> 3
    a, b, c = [(y, z, w), (x, z, w), (x, y, w), (x, y, z)][skipped]
    return (a if g & 1 == 0 else -a) + (b if g & 2 == 0 else -b) + (c if g & 4 == 0 else -c)


def gradient_1d(seed, x, period=0):
    axes, twist = scrambles(seed)
    cell, f = split(x)
    hashes = []
    for c in (wrap(cell, period), wrap(cell + 1, period)):
        hashes.append(step(step(step(0, c, axes[0]), 0, axes[1]), 0, axes[2]))
    g0 = f if ((hashes[0] ^ twist) & 1) == 0 else -f
    g1 = (f - 1) if ((hashes[1] ^ twist) & 1) == 0 else 1 - f
    return 2 * p_lerp(p_fade(f), g0, g1)


def gradient_nd(seed, point, period=None):
    """Gradient noise in 2D, 3D or 4D; the corner loop is written the other way round from the module."""
    axes, twist = scrambles(seed)
    dims = len(point)
    period = period or [0] * dims
    cells, fracs = zip(*(split(c) for c in point))
    total = 0.0
    for corner in range(1 << dims):
        weight = 1.0
        offsets = [(corner >> d) & 1 for d in range(dims)]
        previous = 0
        coords = [wrap(cells[d] + offsets[d], period[d]) for d in range(dims)]
        # 2D is the 3D chain on the plane z = 0; the chain always has three steps, 4D has four.
        chain = coords + [0] * (3 - dims) if dims < 3 else coords
        for d, c in enumerate(chain):
            previous = step(previous, c, axes[d])
        local = [fracs[d] - offsets[d] for d in range(dims)]
        for d in range(dims):
            fade = p_fade(fracs[d])
            weight *= fade if offsets[d] else 1 - fade
        if dims == 4:
            value = grad4(previous, twist, *local)
        else:
            value = grad3(previous, twist, *(local + [0] * (3 - dims)))
        total += weight * value
    return total * (2.0 / 3.0 if dims == 4 else 1.0)


# ---- OpenSimplex2F (KdotJPG, CC0), ported from the Java source ----

PSIZE = 2048
PMASK = 2047


def read_gradient_tables():
    text = (ROOT / "stdlib/Extensions/Noise/simplex_gradients.jai").read_text(encoding="utf-8")
    tables = {}
    for dims in (2, 3, 4):
        body = re.search(rf"GRADIENTS_{dims}D :: float64\.\[(.*?)\];", text, re.DOTALL).group(1)
        values = [float(v) for v in re.findall(r"-?\d+\.\d+(?:e-?\d+)?", body)]
        tables[dims] = [tuple(values[i:i + dims]) for i in range(0, len(values), dims)]
    return tables


GRADS = read_gradient_tables()
assert [len(GRADS[d]) for d in (2, 3, 4)] == [24, 48, 160]


def java_shuffle(seed):
    perm = [0] * PSIZE
    source = list(range(PSIZE))
    for i in range(PSIZE - 1, -1, -1):
        seed = (seed * 6364136223846793005 + 1442695040888963407) & M64
        signed = seed + 31
        signed = (signed & M64)
        if signed >= 1 << 63:
            signed -= 1 << 64
        r = abs(signed) % (i + 1)  # Java's `%` truncates toward zero
        if signed < 0:
            r = -r
        if r < 0:
            r += i + 1
        perm[i] = source[r]
        source[r] = source[i]
    return perm


def fast_floor(x):
    xi = int(x)
    return xi - 1 if x < xi else xi


class Simplex:
    """OpenSimplex2F's tables for one seed."""

    def __init__(self, seed):
        self.perm = java_shuffle(seed)
        self.grad2 = [GRADS[2][p % 24] for p in self.perm]
        self.grad3 = [GRADS[3][p % 48] for p in self.perm]
        self.grad4 = [GRADS[4][p % 160] for p in self.perm]

    def noise2(self, x, y):
        s = 0.366025403784439 * (x + y)
        return self.noise2_skewed(x + s, y + s)

    def noise1(self, x):
        """1D simplex noise as the module header defines it."""
        cell, f = split(x)
        total = 0.0
        for k in (0, 1):
            d = f - k
            a = 1 - d * d
            slope = SLOPE1 if self.perm[(cell + k) & PMASK] & 1 == 0 else -SLOPE1
            total += exact_math.power(a, 4) * slope * d
        return total

    def noise2_skewed(self, xs, ys):
        xsb, ysb = fast_floor(xs), fast_floor(ys)
        xsi, ysi = xs - xsb, ys - ysb
        index = int((ysi - xsi) / 2 + 1)
        ssi = (xsi + ysi) * -0.211324865405187
        xi, yi = xsi + ssi, ysi + ssi
        lookup = [(1, 0), (0, 0), (1, 1), (0, 1)]
        value = 0.0
        for i in range(3):
            xsv, ysv = lookup[index + i]
            ssv = (xsv + ysv) * -0.211324865405187
            dx = xi + (-xsv - ssv)
            dy = yi + (-ysv - ssv)
            attn = 0.5 - dx * dx - dy * dy
            if attn <= 0:
                continue
            pxm, pym = (xsb + xsv) & PMASK, (ysb + ysv) & PMASK
            gx, gy = self.grad2[self.perm[pxm] ^ pym]
            attn *= attn
            value += attn * attn * (gx * dx + gy * dy)
        return value

    def noise3_classic(self, x, y, z):
        r = (2.0 / 3.0) * (x + y + z)
        return self.noise3_bcc(r - x, r - y, r - z)

    def noise3_bcc(self, xr, yr, zr):
        xrb, yrb, zrb = fast_floor(xr), fast_floor(yr), fast_floor(zr)
        xri, yri, zri = xr - xrb, yr - yrb, zr - zrb
        xht, yht, zht = int(xri + 0.5), int(yri + 0.5), int(zri + 0.5)
        index = xht | (yht << 1) | (zht << 2)
        value = 0.0
        c = LOOKUP_3D[index]
        while c is not None:
            dxr, dyr, dzr = xri + c.dxr, yri + c.dyr, zri + c.dzr
            attn = 0.5 - dxr * dxr - dyr * dyr - dzr * dzr
            if attn < 0:
                c = c.next_on_failure
            else:
                pxm, pym, pzm = (xrb + c.xrv) & PMASK, (yrb + c.yrv) & PMASK, (zrb + c.zrv) & PMASK
                gx, gy, gz = self.grad3[self.perm[self.perm[pxm] ^ pym] ^ pzm]
                attn *= attn
                value += attn * attn * (gx * dxr + gy * dyr + gz * dzr)
                c = c.next_on_success
        return value

    def noise4_classic(self, x, y, z, w):
        s = -0.138196601125011 * (x + y + z + w)
        return self.noise4_base(x + s, y + s, z + s, w + s)

    def noise4_base(self, xs, ys, zs, ws):
        value = 0.0
        xsb, ysb, zsb, wsb = fast_floor(xs), fast_floor(ys), fast_floor(zs), fast_floor(ws)
        xsi, ysi, zsi, wsi = xs - xsb, ys - ysb, zs - zsb, ws - wsb
        si_sum = xsi + ysi + zsi + wsi
        ssi = si_sum * 0.309016994374947
        in_lower_half = si_sum < 2
        if in_lower_half:
            xsi, ysi, zsi, wsi = 1 - xsi, 1 - ysi, 1 - zsi, 1 - wsi
            si_sum = 4 - si_sum
        aabb = xsi + ysi - zsi - wsi
        abab = xsi - ysi + zsi - wsi
        abba = xsi - ysi - zsi + wsi
        aabb_score, abab_score, abba_score = abs(aabb), abs(abab), abs(abba)
        if aabb_score > abab_score and aabb_score > abba_score:
            if aabb > 0:
                asi, bsi, vertex, via, vib = zsi, wsi, 0b0011, 0b0111, 0b1011
            else:
                asi, bsi, vertex, via, vib = xsi, ysi, 0b1100, 0b1101, 0b1110
        elif abab_score > abba_score:
            if abab > 0:
                asi, bsi, vertex, via, vib = ysi, wsi, 0b0101, 0b0111, 0b1101
            else:
                asi, bsi, vertex, via, vib = xsi, zsi, 0b1010, 0b1011, 0b1110
        else:
            if abba > 0:
                asi, bsi, vertex, via, vib = ysi, zsi, 0b1001, 0b1011, 0b1101
            else:
                asi, bsi, vertex, via, vib = xsi, wsi, 0b0110, 0b0111, 0b1110
        if bsi > asi:
            via = vib
            asi, bsi = bsi, asi
        if si_sum + asi > 3:
            vertex = via
            if si_sum + bsi > 4:
                vertex = 0b1111
        if in_lower_half:
            xsi, ysi, zsi, wsi = 1 - xsi, 1 - ysi, 1 - zsi, 1 - wsi
            vertex ^= 0b1111
        for i in range(5):
            c = VERTICES_4D[vertex]
            xsb += c.xsv
            ysb += c.ysv
            zsb += c.zsv
            wsb += c.wsv
            xi, yi, zi, wi = xsi + ssi, ysi + ssi, zsi + ssi, wsi + ssi
            dx, dy, dz, dw = xi + c.dx, yi + c.dy, zi + c.dz, wi + c.dw
            attn = 0.5 - dx * dx - dy * dy - dz * dz - dw * dw
            if attn > 0:
                pxm, pym, pzm, pwm = xsb & PMASK, ysb & PMASK, zsb & PMASK, wsb & PMASK
                gx, gy, gz, gw = self.grad4[self.perm[self.perm[self.perm[pxm] ^ pym] ^ pzm] ^ pwm]
                ramped = gx * dx + gy * dy + gz * dz + gw * dw
                attn *= attn
                value += attn * attn * ramped
            if i == 4:
                break
            xsi += c.xsi
            ysi += c.ysi
            zsi += c.zsi
            wsi += c.wsi
            ssi += c.ssi_delta
            score0 = 1.0 + ssi * (-1.0 / 0.309016994374947)
            vertex = 0
            if xsi >= ysi and xsi >= zsi and xsi >= wsi and xsi >= score0:
                vertex = 0b0001
            elif ysi > xsi and ysi >= zsi and ysi >= wsi and ysi >= score0:
                vertex = 0b0010
            elif zsi > xsi and zsi > ysi and zsi >= wsi and zsi >= score0:
                vertex = 0b0100
            elif wsi > xsi and wsi > ysi and wsi > zsi and wsi >= score0:
                vertex = 0b1000
        return value


class LatticePoint3D:
    def __init__(self, xrv, yrv, zrv, lattice):
        self.dxr = -xrv + lattice * 0.5
        self.dyr = -yrv + lattice * 0.5
        self.dzr = -zrv + lattice * 0.5
        self.xrv = xrv + lattice * 1024
        self.yrv = yrv + lattice * 1024
        self.zrv = zrv + lattice * 1024
        self.next_on_failure = None
        self.next_on_success = None


class LatticePoint4D:
    def __init__(self, xsv, ysv, zsv, wsv):
        self.xsv, self.ysv, self.zsv, self.wsv = xsv + 409, ysv + 409, zsv + 409, wsv + 409
        ssv = (xsv + ysv + zsv + wsv) * 0.309016994374947
        self.dx, self.dy, self.dz, self.dw = -xsv - ssv, -ysv - ssv, -zsv - ssv, -wsv - ssv
        self.xsi, self.ysi, self.zsi, self.wsi = 0.2 - xsv, 0.2 - ysv, 0.2 - zsv, 0.2 - wsv
        self.ssi_delta = (0.8 - xsv - ysv - zsv - wsv) * 0.309016994374947


def build_lookup_3d():
    table = []
    for i in range(8):
        i1, j1, k1 = (i >> 0) & 1, (i >> 1) & 1, (i >> 2) & 1
        i2, j2, k2 = i1 ^ 1, j1 ^ 1, k1 ^ 1
        c0 = LatticePoint3D(i1, j1, k1, 0)
        c1 = LatticePoint3D(i1 + i2, j1 + j2, k1 + k2, 1)
        c2 = LatticePoint3D(i1 ^ 1, j1, k1, 0)
        c3 = LatticePoint3D(i1, j1 ^ 1, k1, 0)
        c4 = LatticePoint3D(i1, j1, k1 ^ 1, 0)
        c5 = LatticePoint3D(i1 + (i2 ^ 1), j1 + j2, k1 + k2, 1)
        c6 = LatticePoint3D(i1 + i2, j1 + (j2 ^ 1), k1 + k2, 1)
        c7 = LatticePoint3D(i1 + i2, j1 + j2, k1 + (k2 ^ 1), 1)
        c0.next_on_failure = c0.next_on_success = c1
        c1.next_on_failure = c1.next_on_success = c2
        c2.next_on_failure, c2.next_on_success = c3, c6
        c3.next_on_failure, c3.next_on_success = c4, c5
        c4.next_on_failure = c4.next_on_success = c5
        c5.next_on_failure, c5.next_on_success = c6, None
        c6.next_on_failure, c6.next_on_success = c7, None
        c7.next_on_failure = c7.next_on_success = None
        table.append(c0)
    return table


LOOKUP_3D = build_lookup_3d()
VERTICES_4D = [LatticePoint4D(i & 1, (i >> 1) & 1, (i >> 2) & 1, (i >> 3) & 1) for i in range(16)]


# ---- Orientations: the skew of the classic lattice composed with a rotation ----

SKEW_2D = 0.366025403784439
ROOT2OVER2 = 0.7071067811865476
ROOT3OVER3 = 0.577350269189626
UNSKEW_2D = -0.21132486540518713


def orient_2d(x, y):
    xx = x * ROOT2OVER2
    yy = y * (ROOT2OVER2 * (1 + 2 * SKEW_2D))
    return yy + xx, yy - xx


def orient_3d_xy(x, y, z):
    xy = x + y
    s2 = xy * UNSKEW_2D
    zz = z * ROOT3OVER3
    return x + s2 + zz, y + s2 + zz, xy * -ROOT3OVER3 + zz


def orient_3d_xz(x, y, z):
    xz = x + z
    s2 = xz * UNSKEW_2D
    yy = y * ROOT3OVER3
    xr, zr = x + s2 + yy, z + s2 + yy
    return xr, xz * -ROOT3OVER3 + yy, zr


def orient_4d_xyz_xy(x, y, z, w):
    xy = x + y
    s2 = xy * -0.21132486540518699998
    zz = z * 0.28867513459481294226
    ww = w * 0.2236067977499788
    return x + (zz + ww + s2), y + (zz + ww + s2), xy * -0.57735026918962599998 + (zz + ww), z * -0.866025403784439 + ww


def orient_4d_xyz_xz(x, y, z, w):
    xz = x + z
    s2 = xz * -0.21132486540518699998
    yy = y * 0.28867513459481294226
    ww = w * 0.2236067977499788
    return x + (yy + ww + s2), xz * -0.57735026918962599998 + (yy + ww), z + (yy + ww + s2), y * -0.866025403784439 + ww


def orient_4d_xyz(x, y, z, w):
    xyz = x + y + z
    ww = w * 0.2236067977499788
    s2 = xyz * -0.16666666666666666 + ww
    return x + s2, y + s2, z + s2, -0.5 * xyz + ww


def orient_4d_xy_zw(x, y, z, w):
    s2 = (x + y) * -0.178275657951399372 + (z + w) * 0.215623393288842828
    t2 = (z + w) * -0.403949762580207112 + (x + y) * -0.375199083010075342
    return x + s2, y + s2, z + t2, w + t2


def classic_skew_4d(v):
    s = -0.138196601125011 * sum(v)
    return [c + s for c in v]


def oriented(seed_sim, dims, orientation, p):
    """The orientations by name, in the module's enum order: 0 CLASSIC, 1 IMPROVE_X, 2 IMPROVE_XY, ..."""
    if dims == 2:
        return seed_sim.noise2(*p) if orientation == 0 else seed_sim.noise2_skewed(*orient_2d(*p))
    if dims == 3:
        if orientation == 0:
            return seed_sim.noise3_classic(*p)
        return seed_sim.noise3_bcc(*(orient_3d_xy(*p) if orientation == 2 else orient_3d_xz(*p)))
    if orientation == 0:
        return seed_sim.noise4_classic(*p)
    forms = {4: orient_4d_xyz, 5: orient_4d_xyz_xy, 6: orient_4d_xyz_xz, 7: orient_4d_xy_zw}
    return seed_sim.noise4_base(*forms[orientation](*p))


def check_orientations():
    """Every orientation must be the classic transform followed by a rotation (orthonormal, determinant +-1)."""
    def matrix(fn, dims):
        columns = []
        for k in range(dims):
            e = [0.0] * dims
            e[k] = 1.0
            columns.append(list(fn(*e)))
        return columns  # columns[k] is the image of axis k

    def check_orthonormal(columns, label):
        for a in range(len(columns)):
            for b in range(a, len(columns)):
                dot = sum(x * y for x, y in zip(columns[a], columns[b]))
                assert abs(dot - (1.0 if a == b else 0.0)) < 1e-9, (label, a, b, dot)

    # 2D and 3D: the classic transform of the module is the skew (2D) or a rotation (3D).
    def classic_2d(x, y):
        s = SKEW_2D * (x + y)
        return x + s, y + s

    s2d = matrix(classic_2d, 2)
    inverse_det = s2d[0][0] * s2d[1][1] - s2d[1][0] * s2d[0][1]
    inverse = [[s2d[1][1] / inverse_det, -s2d[1][0] / inverse_det], [-s2d[0][1] / inverse_det, s2d[0][0] / inverse_det]]
    m = matrix(orient_2d, 2)
    # rotation = classic^-1 * m, as columns
    rotation = [[inverse[0][0] * c[0] + inverse[1][0] * c[1], inverse[0][1] * c[0] + inverse[1][1] * c[1]] for c in m]
    check_orthonormal(rotation, "2D IMPROVE_X")

    check_orthonormal(matrix(orient_3d_xy, 3), "3D IMPROVE_XY")
    check_orthonormal(matrix(orient_3d_xz, 3), "3D IMPROVE_XZ")

    def solve(columns, vector):
        """`columns` as a matrix applied to x gives `vector`: Gauss-Jordan."""
        n = len(vector)
        rows = [[columns[c][r] for c in range(n)] + [vector[r]] for r in range(n)]
        for i in range(n):
            pivot = max(range(i, n), key=lambda r: abs(rows[r][i]))
            rows[i], rows[pivot] = rows[pivot], rows[i]
            rows[i] = [v / rows[i][i] for v in rows[i]]
            for r in range(n):
                if r != i:
                    f = rows[r][i]
                    rows[r] = [a - f * b for a, b in zip(rows[r], rows[i])]
        return [rows[r][n] for r in range(n)]

    skew4 = matrix(lambda *v: tuple(classic_skew_4d(v)), 4)
    for label, fn in (("IMPROVE_XYZ", orient_4d_xyz), ("IMPROVE_XYZ_XY", orient_4d_xyz_xy),
                      ("IMPROVE_XYZ_XZ", orient_4d_xyz_xz), ("IMPROVE_XY_ZW", orient_4d_xy_zw)):
        image = matrix(fn, 4)
        # rotation columns: skew4 * r = image  =>  r = skew4^-1 * image
        rotation = [solve(skew4, column) for column in image]
        check_orthonormal(rotation, "4D " + label)


check_orientations()


# ---- 6D and 8D simplex noise on a skewed lattice, for tiled noise ----

SLOPE1 = 3.1604936
ND_RADIUS_SQUARED = 0.5
ND_SCALE_TOP = 108.0


def nd_constants(lanes):
    root = math.sqrt(lanes + 1)
    return (root - 1) / lanes, (1 - 1 / root) / lanes


def simplex_nd(seed, x, window=(0, 1)):
    """Sum the kernel of every lattice point of the skewed lattice in `window` around the cell.

    The module walks the one simplex around the point. This adds up all the lattice points of the cube
    cell (or a wider window) whose kernel is positive, so it needs no knowledge of which are corners.
    """
    lanes = len(x)
    skew, unskew = nd_constants(lanes)
    shift = skew * sum(x)
    cells = [math.floor(c + shift) for c in x]
    total = 0.0
    for flat in range(len(window) ** lanes):
        step = []
        rest = flat
        for _ in range(lanes):
            step.append(window[rest % len(window)])
            rest //= len(window)
        lattice = [c + s for c, s in zip(cells, step)]
        pull = unskew * sum(lattice)
        offset = [x[k] - (lattice[k] - pull) for k in range(lanes)]
        attn = ND_RADIUS_SQUARED - sum(o * o for o in offset)
        if attn <= 0:
            continue
        h = hash_cell(lattice, seed)
        along = sum(offset[k] if (h >> k) & 1 == 0 else -offset[k] for k in range(lanes))
        total += exact_math.power(attn, 4) * along
    return total * ND_SCALE_TOP / math.sqrt(lanes)


def circle(x, period):
    turns = x / period
    turns -= math.floor(turns)
    radius = period / (2 * math.pi)
    angle = turns * (2 * math.pi)
    return radius * exact_math.cos(angle), radius * exact_math.sin(angle)


def simplex_tiled(seed, point, period):
    """Tiled simplex noise in 1D to 4D: the torus sampled by 2D, 4D, 6D or 8D noise."""
    wound = []
    for c, q in zip(point, period):
        wound += circle(c, q)
    if len(point) <= 2:
        sim = Simplex(seed)
        return sim.noise2(*wound) if len(point) == 1 else sim.noise4_classic(*wound)
    return simplex_nd(seed, wound)


def check_nd_constants():
    """The kernel radius never reaches a lattice point outside the simplex, and one corner cannot exceed 1.

    Over random samples the sum over the whole neighbourhood must equal the sum over the cube cell
    (so no point beyond the cell contributes), and the scaled sum must stay inside [-1, 1].
    """
    rng = random.Random(99)
    for lanes in (6, 8):
        peak = 0.0
        for _ in range(150):
            x = [rng.uniform(-3, 3) for _ in range(lanes)]
            narrow = simplex_nd(5, x)
            if _ < 6:
                wide = simplex_nd(5, x, (-1, 0, 1, 2))
                assert abs(narrow - wide) < 1e-9, (lanes, narrow, wide)
            peak = max(peak, abs(narrow))
        assert peak <= 1.0, (lanes, peak)



# ---- Hash, value noise and cellular noise, from the module's definitions ----

def hash32(value, seed):
    return fmix32((value & M32) ^ fmix32((seed ^ 0x9E3779B9) & M32))


def hash_cell(cell, seed):
    h = seed
    for c in cell:
        h = hash32(c, h)
    return h


def unit_float(h):
    return (h >> 8) * (1.0 / 16777216.0)


def signed_float(h):
    return (h >> 8) * (1.0 / 8388608.0) - 1


def value_noise(seed, point, period=None):
    dims = len(point)
    period = period or [0] * dims
    cells, fracs = zip(*(split(c) for c in point))
    total = 0.0
    for corner in range(1 << dims):
        weight = 1.0
        cell = []
        for d in range(dims):
            bit = (corner >> d) & 1
            fade = p_fade(fracs[d])
            weight *= fade if bit else 1 - fade
            cell.append(wrap(cells[d] + bit, period[d]))
        total += weight * signed_float(hash_cell(cell, seed))
    return total


# The largest f2 a sample can have for jitter 1 (see the module header), per dimension; a cell `m` cells
# away along some axis holds no point nearer than `m - 1`, so the cells within `ceil(bound)` of the
# sample's own are all that can matter. Manhattan distances add the axes, so they grow with the dimension.
F2_BOUND = {
    "EUCLIDEAN": {2: 1.8029, 3: 2.0616, 4: 2.2913},
    "SQUARED": {2: 1.8029, 3: 2.0616, 4: 2.2913},
    "MANHATTAN": {2: 2.5, 3: 3.5, 4: 4.5},
    "CHEBYSHEV": {2: 1.5, 3: 1.5, 4: 1.5},
}


def exact_reach(distance, dims):
    return math.ceil(F2_BOUND[distance][dims])


def cellular(seed, point, distance, jitter, period=None, reach=None):
    """The nearest two feature points over every cell within `reach` (the exact reach by default)."""
    dims = len(point)
    period = period or [0] * dims
    reach = exact_reach(distance, dims) if reach is None else reach
    cells, fracs = zip(*(split(c) for c in point))
    jitter = max(0.0, min(1.0, jitter))
    found = []
    offsets = [range(-reach, reach + 1)] * dims

    def walk(axis, chosen):
        if axis == dims:
            yield tuple(chosen)
            return
        for o in offsets[axis]:
            yield from walk(axis + 1, chosen + [o])

    for chosen in walk(0, []):
        wrapped = [wrap(cells[d] + chosen[d], period[d]) for d in range(dims)]
        # The module hashes a 3-element cell in both 2D and 3D, with z = 0 in 2D, and 4 elements in 4D.
        h = hash_cell(wrapped + [0] * (3 - dims), seed)
        rands = [unit_float(h)] + [unit_float(fmix32((h + salt) & M32)) for salt in (0x632BE5AB, 0x2545F491, 0x7F4A7C15)]
        delta = [chosen[d] + 0.5 + (rands[d] - 0.5) * jitter - fracs[d] for d in range(dims)]
        if distance == "MANHATTAN":
            d = sum(abs(v) for v in delta)
        elif distance == "CHEBYSHEV":
            d = max(abs(v) for v in delta)
        else:
            d = sum(v * v for v in delta)
        found.append((d, h))
    found.sort()
    f1, f2 = found[0][0], found[1][0]
    if distance == "EUCLIDEAN":
        f1, f2 = math.sqrt(f1), math.sqrt(f2)
    return f1, f2, found[0][1]


def check_cellular_reach():
    """One more ring of cells never changes f1 or f2, for any jitter and distance: the reach is enough."""
    rng = random.Random(5)
    for dims in (2, 3, 4):
        for kind in F2_BOUND:
            trials = 60 if dims < 4 else (6 if kind == "MANHATTAN" else 25)
            for _ in range(trials):
                jitter = rng.choice([1.0, 1.0, 0.95, 0.5, rng.random()])
                p = sample_point(rng, dims, 40)
                a = cellular(1, p, kind, jitter)
                b = cellular(1, p, kind, jitter, reach=exact_reach(kind, dims) + 1)
                assert abs(a[0] - b[0]) < 1e-12 and abs(a[1] - b[1]) < 1e-12, (dims, kind, jitter, p, a, b)


# ---- The generated source ----

def sample_point(rng, dims, extent):
    return [f32(rng.uniform(-extent, extent)) for _ in range(dims)]


def check_against_reference():
    rng = random.Random(7)
    for _ in range(500):
        x, y, z = (rng.uniform(-300, 300) for _ in range(3))
        assert abs(perlin_reference_3d(x, y, z) - gradient_nd(0, [x, y, z])) < 1e-12
        assert abs(perlin_reference_2d(x, y) - gradient_nd(0, [x, y])) < 1e-12
    # The value the port gives for the input the module's tests also use.
    assert abs(perlin_reference_3d(3.14, 42, 7) - 0.13691995878400012) < 1e-15


def generate():
    check_against_reference()
    check_cellular_reach()
    check_nd_constants()
    rng = random.Random(20240601)
    out = [
        "// Generated by tools/conformance/stdlib/noise.py; do not edit.",
        "// Expected values computed in Python independently of Extensions/Noise. The reference cases are",
        "// Ken Perlin's improved noise (from the method of his SIGGRAPH 2002 paper) and KdotJPG's OpenSimplex2 (CC0); the rest follow the",
        "// definitions in the module header. Inputs are float32, outputs float64.",
        "",
    ]

    # Perlin's reference at seed 0.
    out.append("Perlin_Case :: struct { x: float64; y: float64; z: float64; value: float64; }")
    out.append("PERLIN3_CASES :: Perlin_Case.[")
    out.append(f"    .{{ {number(f32(3.14))}, 42.0, 7.0, {number(perlin_reference_3d(f32(3.14), 42, 7))} }},")
    for _ in range(300):
        x, y, z = sample_point(rng, 3, 200)
        out.append(f"    .{{ {number(x)}, {number(y)}, {number(z)}, {number(perlin_reference_3d(x, y, z))} }},")
    out.append("];")
    out.append("")
    out.append("PERLIN2_CASES :: Perlin_Case.[")
    for _ in range(200):
        x, y = sample_point(rng, 2, 200)
        out.append(f"    .{{ {number(x)}, {number(y)}, 0.0, {number(perlin_reference_2d(x, y))} }},")
    out.append("];")
    out.append("")

    # Seeded gradient noise in 1D to 4D, plain and tiled.
    out.append("Seeded_Case :: struct { seed: u32; dims: s64; p: [4] float64; period: [4] s32; value: float64; }")
    out.append("GRADIENT_CASES :: Seeded_Case.[")
    for seed in (0, 1, 777, 0xDEADBEEF):
        for dims in (1, 2, 3, 4):
            for _ in range(12):
                p = sample_point(rng, dims, 60)
                value = gradient_1d(seed, p[0]) if dims == 1 else gradient_nd(seed, p)
                out.append(f"    .{{ {seed}, {dims}, {array(p + [0.0] * (4 - dims))}, .[0, 0, 0, 0], {number(value)} }},")
    for seed in (0, 31337):
        for dims in (1, 2, 3, 4):
            for _ in range(8):
                period = [rng.randint(1, 9) for _ in range(dims)]
                p = sample_point(rng, dims, 40)
                value = gradient_1d(seed, p[0], period[0]) if dims == 1 else gradient_nd(seed, p, period)
                out.append(f"    .{{ {seed}, {dims}, {array(p + [0.0] * (4 - dims))}, .[{', '.join(str(v) for v in period + [0] * (4 - dims))}], {number(value)} }},")
    out.append("];")
    out.append("")

    out.append("VALUE_CASES :: Seeded_Case.[")
    for seed in (0, 5, 0x9E3779B9):
        for dims in (1, 2, 3, 4):
            for _ in range(10):
                p = sample_point(rng, dims, 60)
                out.append(f"    .{{ {seed}, {dims}, {array(p + [0.0] * (4 - dims))}, .[0, 0, 0, 0], {number(value_noise(seed, p))} }},")
    for seed in (2,):
        for dims in (1, 2, 3, 4):
            for _ in range(8):
                period = [rng.randint(1, 9) for _ in range(dims)]
                p = sample_point(rng, dims, 40)
                out.append(f"    .{{ {seed}, {dims}, {array(p + [0.0] * (4 - dims))}, .[{', '.join(str(v) for v in period + [0] * (4 - dims))}], {number(value_noise(seed, p, period))} }},")
    out.append("];")
    out.append("")

    # OpenSimplex2F.
    out.append("SIMPLEX_CASES :: Seeded_Case.[")
    for seed in (0, 1, 2024, 0x7FFFFFFF, 0xFFFFFFFF):
        sim = Simplex(seed)
        for dims in (1, 2, 3, 4):
            for _ in range(40):
                p = sample_point(rng, dims, 40)
                value = [sim.noise1, sim.noise2, sim.noise3_classic, sim.noise4_classic][dims - 1](*p)
                out.append(f"    .{{ {seed}, {dims}, {array(p + [0.0] * (4 - dims))}, .[0, 0, 0, 0], {number(value)} }},")
    out.append("];")
    out.append("")

    # The orientations; `orientation` is the index in Simplex_Orientation.
    out.append("Oriented_Case :: struct { seed: u32; dims: s64; orientation: s64; p: [4] float64; value: float64; }")
    out.append("ORIENTED_CASES :: Oriented_Case.[")
    for seed in (0, 7, 2024, 0xFFFFFFFF):
        sim = Simplex(seed)
        for dims, kinds in ((2, (1,)), (3, (2, 3)), (4, (4, 5, 6, 7))):
            for orientation in kinds:
                for _ in range(15):
                    p = sample_point(rng, dims, 40)
                    value = oriented(sim, dims, orientation, p)
                    out.append(f"    .{{ {seed}, {dims}, {orientation}, {array(p + [0.0] * (4 - dims))}, {number(value)} }},")
    out.append("];")
    out.append("")

    # Tiled simplex noise: `period` is in the units of `p`.
    out.append("Tiled_Simplex_Case :: struct { seed: u32; dims: s64; p: [4] float64; period: [4] float64; value: float64; }")
    out.append("TILED_SIMPLEX_CASES :: Tiled_Simplex_Case.[")
    for seed in (0, 3, 0xBEEF):
        for dims in (1, 2, 3, 4):
            for _ in range(15):
                period = [f32(rng.uniform(1.5, 9)) for _ in range(dims)]
                p = sample_point(rng, dims, 30)
                value = simplex_tiled(seed, p, period)
                out.append(f"    .{{ {seed}, {dims}, {array(p + [0.0] * (4 - dims))}, {array(period + [0.0] * (4 - dims))}, {number(value)} }},")
    out.append("];")
    out.append("")

    out.append("Shuffle_Case :: struct { seed: u32; first: [8] u16; last: [4] u16; sum: s64; }")
    out.append("SHUFFLE_CASES :: Shuffle_Case.[")
    for seed in (0, 1, 2024, 0xFFFFFFFF):
        perm = java_shuffle(seed)
        out.append(f"    .{{ {seed}, .[{', '.join(str(v) for v in perm[:8])}], .[{', '.join(str(v) for v in perm[-4:])}], {sum(i * v for i, v in enumerate(perm))} }},")
    out.append("];")
    out.append("")

    # The hash.
    out.append("Hash_Case :: struct { cell: [4] s32; count: s64; seed: u32; value: u32; }")
    out.append("HASH_CASES :: Hash_Case.[")
    for seed in (0, 1, 0xCAFEBABE):
        for count in (1, 2, 3, 4):
            for _ in range(6):
                cell = [rng.randint(-1000, 1000) for _ in range(count)]
                out.append(f"    .{{ .[{', '.join(str(v) for v in cell + [0] * (4 - count))}], {count}, {seed}, {hash_cell(cell, seed)} }},")
    out.append("    .{ .[0, 0, 0, 0], 1, 0, " + str(hash_cell([0], 0)) + " },")
    out.append("    .{ .[-1, 0, 0, 0], 1, 0, " + str(hash_cell([-1], 0)) + " },")
    out.append("];")
    out.append("")

    # Cellular noise.
    out.append("Cellular_Case :: struct { seed: u32; dims: s64; p: [4] float64; period: [4] s32; distance: s64; jitter: float64; f1: float64; f2: float64; id: u32; }")
    out.append("CELLULAR_CASES :: Cellular_Case.[")
    kinds = ["EUCLIDEAN", "SQUARED", "MANHATTAN", "CHEBYSHEV"]
    for seed in (0, 9):
        for dims in (2, 3, 4):
            for index, kind in enumerate(kinds):
                for jitter in (1.0, 0.6, 0.0):
                    for _ in range(4 if dims == 4 else 5):
                        p = sample_point(rng, dims, 50)
                        f1, f2, ident = cellular(seed, p, kind, jitter)
                        out.append(f"    .{{ {seed}, {dims}, {array(p + [0.0] * (4 - dims))}, .[0, 0, 0, 0], {index}, {number(jitter)}, {number(f1)}, {number(f2)}, {ident} }},")
    for dims in (2, 3, 4):
        for _ in range(8):
            period = [rng.randint(1, 7) for _ in range(dims)]
            p = sample_point(rng, dims, 30)
            f1, f2, ident = cellular(4, p, "EUCLIDEAN", 1.0, period)
            out.append(f"    .{{ 4, {dims}, {array(p + [0.0] * (4 - dims))}, .[{', '.join(str(v) for v in period + [0] * (4 - dims))}], 0, 1.0, {number(f1)}, {number(f2)}, {ident} }},")
    out.append("];")
    out.append("")

    # Samples where a 3 by 3 (by 3) search is not enough: the second nearest point (or the nearest, at high
    # jitter) lies in the ring beyond. They are rare, about 1 in 1000 near the cell corners and edges
    # where they occur, so the samples are drawn from there.
    out.append("WIDE_CELLULAR_CASES :: Cellular_Case.[")
    for dims, wanted in ((2, 12), (3, 4)):
        found = 0
        while found < wanted:
            p = [f32(math.floor(rng.uniform(-50, 50)) + rng.choice([0.0, 0.03, 0.97, 0.999])) for _ in range(dims)]
            near = cellular(2, p, "EUCLIDEAN", 1.0, reach=1)
            if near[1] <= 1.0:
                continue
            far = cellular(2, p, "EUCLIDEAN", 1.0)
            if abs(near[0] - far[0]) > 1e-9 or abs(near[1] - far[1]) > 1e-9:
                found += 1
                out.append(f"    .{{ 2, {dims}, {array(p + [0.0] * (4 - dims))}, .[0, 0, 0, 0], 0, 1.0, {number(far[0])}, {number(far[1])}, {far[2]} }},")
    out.append("];")
    out.append("")

    return "\n".join(out) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[1])
    parser.add_argument("--output", type=Path, help="the file to write (default: target/noise-conformance/expected.jai)")
    path = parser.parse_args().output or output_dir("noise-conformance", "expected.jai")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(generate(), newline="\n", encoding="utf-8")
    print(path)


if __name__ == "__main__":
    main()
