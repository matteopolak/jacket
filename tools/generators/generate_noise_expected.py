#!/usr/bin/env python3
"""Write the expected values for the Extensions/Noise tests, computed without the module.

    PYTHONPATH=tools python3 tools/generators/generate_noise_expected.py [--check] [--formatter <jaifmt>]

Three sources, all in float64 with the Python standard library only:

- Ken Perlin's improved noise, ported from his published Java reference (`ImprovedNoise.java`, 2D and
  3D with its 256-entry table). The module's gradient noise with seed 0 must give the same values.
- OpenSimplex2F by KdotJPG (CC0, https://github.com/KdotJPG/OpenSimplex2), ported from
  `OpenSimplex2F.java`: `noise2`, `noise3_Classic` and `noise4_Classic`, with its seeded shuffle.
  The gradient tables are the ones in `stdlib/Extensions/Noise/simplex_gradients.jai`.
- The module's own definitions where there is no published reference: seeded gradient noise, 1D and
  4D gradient noise, value noise, cellular noise and the integer hash. Each is written out again here
  from the definition in the module header, and for seed 0 the 2D and 3D gradient noise is checked
  against the reference port before anything is written.

Sample points are random but fixed by a seed and rounded to float32, so the module and this script
see the same inputs.
"""

import math
import random
import re
import struct

from generators.jai_codegen import emit_generated, generator_parser
from toolkit.repo import ROOT

OUTPUTS = ["stdlib/Extensions/Noise/tests/data/expected.jai"]
FORMATTED = True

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


# ---- Ken Perlin's reference (ImprovedNoise.java) ----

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
P = PERMUTE + PERMUTE


def p_fade(t):
    return t * t * t * (t * (t * 6 - 15) + 10)


def p_lerp(t, a, b):
    return a + t * (b - a)


def p_grad(hash_code, x, y, z):
    h = hash_code & 15
    u = x if h < 8 else y
    v = y if h < 4 else (x if h == 12 or h == 14 else z)
    return (u if (h & 1) == 0 else -u) + (v if (h & 2) == 0 else -v)


def perlin_reference_3d(x, y, z):
    X, Y, Z = floor_int(x) & 255, floor_int(y) & 255, floor_int(z) & 255
    x -= floor_int(x)
    y -= floor_int(y)
    z -= floor_int(z)
    u, v, w = p_fade(x), p_fade(y), p_fade(z)
    A = P[X] + Y
    AA = P[A] + Z
    AB = P[A + 1] + Z
    B = P[X + 1] + Y
    BA = P[B] + Z
    BB = P[B + 1] + Z
    return p_lerp(w,
                  p_lerp(v, p_lerp(u, p_grad(P[AA], x, y, z), p_grad(P[BA], x - 1, y, z)),
                         p_lerp(u, p_grad(P[AB], x, y - 1, z), p_grad(P[BB], x - 1, y - 1, z))),
                  p_lerp(v, p_lerp(u, p_grad(P[AA + 1], x, y, z - 1), p_grad(P[BA + 1], x - 1, y, z - 1)),
                         p_lerp(u, p_grad(P[AB + 1], x, y - 1, z - 1), p_grad(P[BB + 1], x - 1, y - 1, z - 1))))


def perlin_reference_2d(x, y):
    X, Y = floor_int(x) & 255, floor_int(y) & 255
    x -= floor_int(x)
    y -= floor_int(y)
    u = p_fade(x)
    A = P[X] + Y
    B = P[X + 1] + Y
    return p_lerp(p_fade(y),
                  p_lerp(u, p_grad(P[P[A]], x, y, 0), p_grad(P[P[B]], x - 1, y, 0)),
                  p_lerp(u, p_grad(P[P[A + 1]], x, y - 1, 0), p_grad(P[P[B + 1]], x - 1, y - 1, 0)))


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
    text = (ROOT / "stdlib/Extensions/Noise/simplex_gradients.jai").read_text()
    tables = {}
    for dims in (2, 3, 4):
        body = re.search(rf"GRADIENTS_{dims}D :: float64\.\[(.*?)\];", text, re.S).group(1)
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
        xs, ys = x + s, y + s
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


def cellular(seed, point, distance, jitter, period=None, reach=1):
    """The nearest two feature points over a (2 * reach + 1)-wide window of cells."""
    dims = len(point)
    period = period or [0] * dims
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
        # The module hashes a 3-element cell in both 2D and 3D, with z = 0 in 2D.
        h = hash_cell(wrapped + [0] * (3 - dims), seed)
        rands = [unit_float(h), unit_float(fmix32((h + 0x632BE5AB) & M32)), unit_float(fmix32((h + 0x2545F491) & M32))]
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


# ---- The generated source ----

def sample_point(rng, dims, extent):
    return [f32(rng.uniform(-extent, extent)) for _ in range(dims)]


def check_against_reference():
    rng = random.Random(7)
    for _ in range(500):
        x, y, z = (rng.uniform(-300, 300) for _ in range(3))
        assert abs(perlin_reference_3d(x, y, z) - gradient_nd(0, [x, y, z])) < 1e-12
        assert abs(perlin_reference_2d(x, y) - gradient_nd(0, [x, y])) < 1e-12
    # Ken Perlin's published check value for the reference implementation.
    assert abs(perlin_reference_3d(3.14, 42, 7) - 0.13691995878400012) < 1e-15


def generate():
    check_against_reference()
    rng = random.Random(20240601)
    out = [
        "// Generated by tools/generators/generate_noise_expected.py; do not edit.",
        "// Expected values computed in Python independently of Extensions/Noise. The reference cases are",
        "// Ken Perlin's improved noise (ImprovedNoise.java) and KdotJPG's OpenSimplex2F (CC0); the rest follow the",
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
        for dims in (2, 3, 4):
            for _ in range(40):
                p = sample_point(rng, dims, 100)
                value = [sim.noise2, sim.noise3_classic, sim.noise4_classic][dims - 2](*p)
                out.append(f"    .{{ {seed}, {dims}, {array(p + [0.0] * (4 - dims))}, .[0, 0, 0, 0], {number(value)} }},")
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
    out.append("Cellular_Case :: struct { seed: u32; dims: s64; p: [3] float64; period: [3] s32; distance: s64; jitter: float64; f1: float64; f2: float64; id: u32; }")
    out.append("CELLULAR_CASES :: Cellular_Case.[")
    kinds = ["EUCLIDEAN", "SQUARED", "MANHATTAN", "CHEBYSHEV"]
    for seed in (0, 9):
        for dims in (2, 3):
            for index, kind in enumerate(kinds):
                for jitter in (1.0, 0.6):
                    for _ in range(5):
                        p = sample_point(rng, dims, 50)
                        f1, f2, ident = cellular(seed, p, kind, jitter)
                        out.append(f"    .{{ {seed}, {dims}, {array(p + [0.0] * (3 - dims))}, .[0, 0, 0], {index}, {number(jitter)}, {number(f1)}, {number(f2)}, {ident} }},")
    for dims in (2, 3):
        for _ in range(8):
            period = [rng.randint(1, 7) for _ in range(dims)]
            p = sample_point(rng, dims, 30)
            f1, f2, ident = cellular(4, p, "EUCLIDEAN", 1.0, period)
            out.append(f"    .{{ 4, {dims}, {array(p + [0.0] * (3 - dims))}, .[{', '.join(str(v) for v in period + [0] * (3 - dims))}], 0, 1.0, {number(f1)}, {number(f2)}, {ident} }},")
    out.append("];")
    out.append("")

    # How often a 3 by 3 search misses the true two nearest points: the module documents the result.
    miss_f1 = miss_f2 = 0
    trials = 20000
    for _ in range(trials):
        p = sample_point(rng, 2, 50)
        near = cellular(0, p, "EUCLIDEAN", 1.0, reach=1)
        far = cellular(0, p, "EUCLIDEAN", 1.0, reach=2)
        miss_f1 += abs(near[0] - far[0]) > 1e-12
        miss_f2 += abs(near[1] - far[1]) > 1e-12
    out.append(f"// A 3 by 3 search differed from a 5 by 5 search in {miss_f1} of {trials} 2D samples for f1 and {miss_f2} for f2.")

    return "\n".join(out) + "\n"


def main():
    args = generator_parser(__doc__.split("\n")[0]).parse_args()
    emit_generated(ROOT / OUTPUTS[0], generate(), args.formatter, args.check)


if __name__ == "__main__":
    main()
