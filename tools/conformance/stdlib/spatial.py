#!/usr/bin/env python3
"""Write the expected values for the Extensions/Spatial tests, computed without the module.

    python3 tools/conformance/stdlib/spatial.py [--output FILE]

Seeded random scenes in 2D and 3D, on a grid of quarter units so float32 holds every input exactly,
with brute-force answers from exact `fractions.Fraction` arithmetic: which boxes meet a query box,
sphere, segment or triangle (closed intervals, so touching counts), the nearest box along a ray by
the slab method of Kay and Kajiya (with every box tied for nearest, under a few distance limits), the
same for a shrunk box inside each item, which boxes a view frustum may show (the six clip-space
planes, and the exact separating-axis test for the convex view volume), and the answers after every
step of random insert, delete and move sequences. Scenes cover mixed sizes, degenerate and empty
boxes, boxes on cell boundaries, negative and far-away coordinates, and identical boxes. Ray
directions are powers of two, so every distance is exact in float32. Item `i` of a scene is the
handle `i * 37 + 5`, and each answer is a bit set over the item numbers. Inputs come from fixed seeds,
so the output only changes when this script does.

`jacket test` runs it before building the tests when one reads `spatial-conformance/`, and the file
goes to `target/spatial-conformance/expected.jai` (the output directory) unless `--output` says
otherwise. Nothing it writes is committed.
"""

import argparse
import random
from fractions import Fraction
from pathlib import Path

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir

SEED = 20260301
ZERO = Fraction(0)
HANDLES = 48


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


def vec(values, n=3):
    padded = list(values) + [ZERO] * (n - len(values))
    return ".[" + ", ".join(number(v) for v in padded) + "]"


def flag(value):
    return "true" if value else "false"


def mask(indexes):
    bits = 0
    for i in indexes:
        bits |= 1 << i
    return f"0x{bits:x}"


def quarter(rng, low, high):
    """A random multiple of 1/4 between `low` and `high`, as an exact fraction."""
    return Fraction(rng.randint(int(low * 4), int(high * 4)), 4)


def point(rng, n, low, high):
    return [quarter(rng, low, high) for _ in range(n)]


# ---- the answers ----

def empty(lo, hi):
    return any(a > b for a, b in zip(lo, hi))


def boxes_overlap(alo, ahi, blo, bhi):
    return all(alo[i] <= bhi[i] and blo[i] <= ahi[i] for i in range(len(alo)))


def sphere_box(c, r, lo, hi):
    squared = sum(max(lo[i] - c[i], ZERO, c[i] - hi[i]) ** 2 for i in range(len(c)))
    return squared <= r * r


def ray_box(o, d, lo, hi):
    """(hit, distance): the slab interval of the ray clipped to t >= 0 (Kay and Kajiya)."""
    enter, leave = None, None
    for i in range(len(o)):
        if d[i] == 0:
            if o[i] < lo[i] or o[i] > hi[i]:
                return False, ZERO
            continue
        t1, t2 = (lo[i] - o[i]) / d[i], (hi[i] - o[i]) / d[i]
        t1, t2 = min(t1, t2), max(t1, t2)
        enter = t1 if enter is None else max(enter, t1)
        leave = t2 if leave is None else min(leave, t2)
    if enter is not None and enter > leave:
        return False, ZERO
    if leave is not None and leave < 0:
        return False, ZERO
    return True, max(enter, ZERO) if enter is not None else ZERO


def segment_box(a, b, lo, hi):
    d = [y - x for x, y in zip(a, b)]
    hit, distance = ray_box(a, d, lo, hi)
    return hit and distance <= 1


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def sub(a, b):
    return [x - y for x, y in zip(a, b)]


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def triangle_box(tri, lo, hi):
    """Separating axis test of a 3D triangle and a box (Akenine-Moeller): 13 axes, touching counts."""
    corners = [[lo[0] if i & 1 == 0 else hi[0], lo[1] if i & 2 == 0 else hi[1], lo[2] if i & 4 == 0 else hi[2]] for i in range(8)]
    edges = [sub(tri[1], tri[0]), sub(tri[2], tri[1]), sub(tri[0], tri[2])]
    unit = [[Fraction(int(i == k)) for i in range(3)] for k in range(3)]
    axes = list(unit) + [cross(edges[0], edges[1])] + [cross(e, u) for e in edges for u in unit]
    for axis in axes:
        if not any(axis):
            continue
        t = [dot(axis, p) for p in tri]
        b = [dot(axis, p) for p in corners]
        if max(t) < min(b) or max(b) < min(t):
            return False
    return True


def nearest(items, boxes, o, d, limit):
    """(found, distance, tied item numbers): the nearest hit not beyond `limit` (None: no limit)."""
    best, tied = None, []
    for i, (lo, hi) in enumerate(boxes):
        if items[i] is None or empty(lo, hi):
            continue
        hit, distance = ray_box(o, d, lo, hi)
        if not hit or (limit is not None and distance > limit):
            continue
        if best is None or distance < best:
            best, tied = distance, [i]
        elif distance == best:
            tied.append(i)
    return best is not None, best if best is not None else ZERO, tied


def shrunk(lo, hi):
    """The box shrunk by a quarter on each side, to its middle where it is narrower than half."""
    s = [min(Fraction(1, 4), (b - a) / 2) for a, b in zip(lo, hi)]
    return [a + x for a, x in zip(lo, s)], [b - x for b, x in zip(hi, s)]


# ---- scenes ----

DIRECTIONS = [Fraction(v) for v in ("0", "1/4", "-1/4", "1/2", "-1/2", "1", "-1", "2", "-2", "4", "-4")]
FLAVORS = ["mixed", "degenerate", "lattice", "negative", "identical", "spread", "view"]


def item_box(rng, n, flavor):
    if flavor == 1:
        c = point(rng, n, -8, 8)
        h = [ZERO if rng.random() < 0.5 else quarter(rng, 0.25, 1) for _ in range(n)]
        lo, hi = [a - x for a, x in zip(c, h)], [a + x for a, x in zip(c, h)]
        if rng.random() < 0.05:
            k = rng.randrange(n)
            lo[k], hi[k] = hi[k] + Fraction(1, 4), lo[k]
        return lo, hi
    if flavor == 2:
        lo = [Fraction(2 * rng.randint(-6, 6)) for _ in range(n)]
        return lo, [a + Fraction(rng.choice([0, 0, 2, 2, 2, 4] if rng.random() < 0.2 else [0, 2])) for a in lo]
    if flavor == 3:
        c = point(rng, n, -600, -570)
    elif flavor == 5:
        c = point(rng, n, -4, 4) if rng.random() < 0.25 else point(rng, n, -3000, 3000)
    elif flavor == 6:
        c = point(rng, n, -14, 14)
    else:
        c = point(rng, n, -16, 16)
    h = [quarter(rng, 0.25, 1 if flavor == 5 else 1.5) for _ in range(n)]
    return [a - x for a, x in zip(c, h)], [a + x for a, x in zip(c, h)]


def scene_boxes(rng, n, flavor, count):
    if flavor == 4:
        pool = [item_box(rng, n, rng.choice([0, 2])) for _ in range(6)]
        return [rng.choice(pool) for _ in range(count)]
    return [item_box(rng, n, flavor) for _ in range(count)]


def area_query(rng, n, boxes, flavor):
    live = [b for b in boxes if not empty(*b)]
    lo, hi = rng.choice(live) if live else ([ZERO] * n, [ZERO] * n)
    mode = rng.randrange(6)
    if mode == 0:  # near an item
        c = [(a + b) / 2 + quarter(rng, -3, 3) for a, b in zip(lo, hi)]
        h = [quarter(rng, 0, 5) for _ in range(n)]
        return [a - x for a, x in zip(c, h)], [a + x for a, x in zip(c, h)]
    if mode == 1:  # touching a face of an item
        k = rng.randrange(n)
        qlo = [a + quarter(rng, -1, 1) for a in lo]
        qhi = [max(a, b) for a, b in zip(qlo, [b + quarter(rng, -1, 1) for b in hi])]
        if rng.random() < 0.5:
            qlo[k], qhi[k] = hi[k], hi[k] + quarter(rng, 0, 2)
        else:
            qlo[k], qhi[k] = lo[k] - quarter(rng, 0, 2), lo[k]
        return qlo, qhi
    if mode == 2:  # a point on a corner of an item
        c = [rng.choice([a, b]) for a, b in zip(lo, hi)]
        return list(c), list(c)
    if mode == 3:  # covers everything
        return [a - 100000 for a in lo], [a + 100000 for a in lo]
    if mode == 4:  # a lattice box
        a = [Fraction(2 * rng.randint(-8, 8)) for _ in range(n)]
        return a, [x + Fraction(2 * rng.randint(0, 3)) for x in a]
    c = point(rng, n, -20, 20)
    h = [quarter(rng, 0, 4) for _ in range(n)]
    return [a - x for a, x in zip(c, h)], [a + x for a, x in zip(c, h)]


TRIPLES_2D = [(Fraction(3, 4), Fraction(1), Fraction(5, 4)), (Fraction(3), Fraction(4), Fraction(5)),
              (Fraction(3, 2), Fraction(2), Fraction(5, 2))]
TRIPLES_3D = TRIPLES_2D + [(Fraction(2), Fraction(3), Fraction(6), Fraction(7)), (Fraction(1), Fraction(2), Fraction(2), Fraction(3))]


def radius_query(rng, n, boxes):
    live = [b for b in boxes if not empty(*b)]
    lo, hi = rng.choice(live) if live else ([ZERO] * n, [ZERO] * n)
    if rng.random() < 0.5:
        # a ball that exactly touches a corner of the item: a Pythagorean offset from it
        offset = list(rng.choice(TRIPLES_2D if n == 2 else TRIPLES_3D))
        radius = offset.pop()
        offset += [ZERO] * (n - len(offset))
        rng.shuffle(offset)
        corner = [rng.choice([(a, 1), (b, -1)]) for a, b in zip(lo, hi)]
        return [c + s * x for (c, s), x in zip(corner, offset)], radius
    c = [(a + b) / 2 + quarter(rng, -4, 4) for a, b in zip(lo, hi)]
    return c, quarter(rng, 0, 6)


def segment_query(rng, n, boxes):
    live = [b for b in boxes if not empty(*b)]
    lo, hi = rng.choice(live) if live else ([ZERO] * n, [ZERO] * n)
    c = [rng.choice([a, b]) for a, b in zip(lo, hi)]
    a = [x + quarter(rng, -6, 6) for x in c]
    if rng.random() < 0.3:
        return a, c  # ends on the item
    if rng.random() < 0.5:
        return a, [2 * y - x + quarter(rng, -1, 1) for x, y in zip(a, c)]  # runs through it
    return a, [x + quarter(rng, -8, 8) for x in c]


def triangle_query(rng, boxes):
    live = [b for b in boxes if not empty(*b)]
    lo, hi = rng.choice(live)
    while True:
        c = [(a + b) / 2 for a, b in zip(lo, hi)]
        tri = [[x + quarter(rng, -2.5, 2.5) for x in c] for _ in range(3)]
        if any(cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]))):
            return tri


def ray_query(rng, n, boxes):
    live = [b for b in boxes if not empty(*b)]
    lo, hi = rng.choice(live) if live else ([ZERO] * n, [ZERO] * n)
    while True:
        d = [rng.choice(DIRECTIONS) for _ in range(n)]
        if any(d):
            break
    mode = rng.randrange(4)
    if mode == 0:  # aimed at a corner of an item: grazing and touching hits
        t = rng.choice([Fraction(v) for v in ("1/4", "1/2", "1", "2", "3", "4", "8")])
        corner = [rng.choice([a, b]) for a, b in zip(lo, hi)]
        return [c - t * x for c, x in zip(corner, d)], d
    if mode == 1:  # starts inside an item
        return [rng.choice([a, b, (a + b) / 2]) for a, b in zip(lo, hi)], d
    return point(rng, n, -22, 22), d


def limits(rng, found, distance):
    out = [None]
    if found:
        out += [distance, distance + Fraction(1, 16)]
        if distance >= Fraction(1, 16):
            out.append(distance - Fraction(1, 16))
    out.append(quarter(rng, 0, 20))
    return out


def clip(m, p):
    v = list(p) + [Fraction(1)]
    return [sum(m[r][c] * v[c] for c in range(4)) for r in range(4)]


def plane_values(m, p):
    c = clip(m, p)
    return [c[3] + c[0], c[3] - c[0], c[3] + c[1], c[3] - c[1], c[2], c[3] - c[2]]


def inverse(m):
    n = 4
    a = [list(row) + [Fraction(int(i == j)) for j in range(n)] for i, row in enumerate(m)]
    for col in range(n):
        pivot = next(r for r in range(col, n) if a[r][col] != 0)
        a[col], a[pivot] = a[pivot], a[col]
        p = a[col][col]
        a[col] = [x / p for x in a[col]]
        for r in range(n):
            if r != col and a[r][col] != 0:
                f = a[r][col]
                a[r] = [x - f * y for x, y in zip(a[r], a[col])]
    return [row[n:] for row in a]


def matmul(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(4)) for j in range(4)] for i in range(4)]


def view_projection(rng):
    a, b = Fraction(rng.choice([1, 2])), Fraction(rng.choice([1, 2]))
    near, far = Fraction(rng.choice([1, 2])), Fraction(rng.choice([6, 10]))
    c, d = far / (near - far), near * far / (near - far)
    proj = [[a, 0, 0, 0], [0, b, 0, 0], [0, 0, c, d], [0, 0, -1, 0]]
    axes = [0, 1, 2]
    rng.shuffle(axes)
    view = [[ZERO] * 4 for _ in range(4)]
    for row, axis in enumerate(axes):
        view[row][axis] = Fraction(rng.choice([1, -1]))
        view[row][3] = Fraction(rng.randint(-4, 4))
    view[3][3] = Fraction(1)
    if rng.random() < 0.5:
        view[0][1] += Fraction(1, 2)
    return matmul([[Fraction(x) for x in row] for row in proj], view)


def hull_corners(m):
    inv = inverse(m)
    corners = []
    for x in (-1, 1):
        for y in (-1, 1):
            for z in (0, 1):
                v = [sum(inv[r][c] * Fraction(h) for c, h in enumerate((x, y, z, 1))) for r in range(4)]
                corners.append([v[0] / v[3], v[1] / v[3], v[2] / v[3]])
    return corners


def frustum_hits(m, corners, boxes):
    """(maybe visible, exactly intersecting, ties): items by the six planes, by the separating
    axes of the convex view volume, and the items a plane touches exactly, which rounding decides."""
    maybe, exact, ties = [], [], []
    edges = [sub(corners[i], corners[j]) for i in range(8) for j in range(i + 1, 8) if bin(i ^ j).count("1") == 1]
    normals = [cross(edges[i], edges[j]) for i in range(len(edges)) for j in range(i + 1, len(edges))]
    for index, (lo, hi) in enumerate(boxes):
        if empty(lo, hi):
            continue
        box = [[lo[0] if i & 1 == 0 else hi[0], lo[1] if i & 2 == 0 else hi[1], lo[2] if i & 4 == 0 else hi[2]] for i in range(8)]
        values = [plane_values(m, p) for p in box]
        peaks = [max(v[k] for v in values) for k in range(6)]
        if any(p == 0 for p in peaks):
            ties.append(index)
        if all(p >= 0 for p in peaks):
            maybe.append(index)
        axes = [[Fraction(int(i == k)) for i in range(3)] for k in range(3)] + normals
        axes += [cross(u, e) for u in axes[:3] for e in edges]
        separated = False
        for axis in axes:
            if not any(axis):
                continue
            a = [dot(axis, p) for p in corners]
            b = [dot(axis, p) for p in box]
            if max(a) < min(b) or max(b) < min(a):
                separated = True
                break
        if not separated:
            exact.append(index)
    assert set(exact) <= set(maybe) | set(ties), "the plane test must keep every box that meets the volume"
    return maybe, exact, ties


# ---- the output ----

def generate():
    rng = random.Random(SEED)
    scenes, items, areas, spheres, segments, triangles, rays, frustums = [], [], [], [], [], [], [], []
    ops, edits = [], []

    for dims in (2, 3):
        for flavor in range(7 if dims == 3 else 6):
            for _ in range(4 if flavor == 6 else 3):
                count = rng.randint(24, 64)
                boxes = scene_boxes(rng, dims, flavor, count)
                row = dict(dims=dims, flavor=flavor, items=len(items), item_count=count)
                items += [f".{{ {vec(lo)}, {vec(hi)} }}" for lo, hi in boxes]

                row["areas"] = len(areas)
                for _ in range(14):
                    lo, hi = area_query(rng, dims, boxes, flavor)
                    hits = [i for i, b in enumerate(boxes) if not empty(*b) and boxes_overlap(lo, hi, *b)]
                    areas.append(f".{{ {vec(lo)}, {vec(hi)}, {mask(hits)} }}")
                row["area_count"] = len(areas) - row["areas"]

                row["spheres"] = len(spheres)
                for _ in range(14):
                    c, r = radius_query(rng, dims, boxes)
                    hits = [i for i, b in enumerate(boxes) if not empty(*b) and sphere_box(c, r, *b)]
                    spheres.append(f".{{ {vec(c)}, {number(r)}, {mask(hits)} }}")
                row["sphere_count"] = len(spheres) - row["spheres"]

                row["segments"] = len(segments)
                for _ in range(10):
                    a, b = segment_query(rng, dims, boxes)
                    hits = [i for i, bx in enumerate(boxes) if not empty(*bx) and segment_box(a, b, *bx)]
                    segments.append(f".{{ {vec(a)}, {vec(b)}, {mask(hits)} }}")
                row["segment_count"] = len(segments) - row["segments"]

                row["triangles"] = len(triangles)
                if dims == 3:
                    for _ in range(10):
                        tri = triangle_query(rng, boxes)
                        hits = [i for i, b in enumerate(boxes) if not empty(*b) and triangle_box(tri, *b)]
                        triangles.append(f".{{ {vec(tri[0])}, {vec(tri[1])}, {vec(tri[2])}, {mask(hits)} }}")
                row["triangle_count"] = len(triangles) - row["triangles"]

                row["rays"] = len(rays)
                inner = [shrunk(*b) if not empty(*b) else b for b in boxes]
                for _ in range(24):
                    o, d = ray_query(rng, dims, boxes)
                    live = [True] * count
                    found, distance, _ = nearest(live, boxes, o, d, None)
                    for limit in limits(rng, found, distance):
                        f, dist, tied = nearest(live, boxes, o, d, limit)
                        ef, edist, etied = nearest(live, inner, o, d, limit)
                        rays.append(f".{{ {vec(o)}, {vec(d)}, {number(limit) if limit is not None else '-1.0'}, "
                                    f"{flag(f)}, {number(dist)}, {mask(tied)}, {flag(ef)}, {number(edist)}, {mask(etied)} }}")
                row["ray_count"] = len(rays) - row["rays"]

                row["frustums"] = len(frustums)
                if dims == 3 and flavor in (0, 1, 2, 4, 6):
                    for _ in range(3 if flavor == 6 else 1):
                        m = view_projection(rng)
                        maybe, exact, ties = frustum_hits(m, hull_corners(m), boxes)
                        flat = [m[r][c] for r in range(4) for c in range(4)]
                        frustums.append(f".{{ .[{', '.join(number(x) for x in flat)}], {mask(maybe)}, {mask(exact)}, {mask(ties)} }}")
                row["frustum_count"] = len(frustums) - row["frustums"]
                scenes.append(row)

    # Edit sequences: some items, then inserts, deletes and moves, each followed by the answers
    # for fixed probes over the items that are live.
    for dims in (2, 3):
        for kind in range(6):
            flavor = [0, 1, 2, 0, 3, 4][kind]
            start = rng.randint(0, 24)
            live = [None] * HANDLES
            boxes = [item_box(rng, dims, flavor) for _ in range(HANDLES)]
            first = len(items)
            for i in range(start):
                live[i] = True
            items += [f".{{ {vec(lo)}, {vec(hi)} }}" for lo, hi in boxes[:start]]
            probe_lo, probe_hi = area_query(rng, dims, boxes, flavor)
            probe_lo = [a - 3 for a in probe_lo]
            probe_hi = [a + 8 for a in probe_hi]
            c, r = radius_query(rng, dims, boxes)
            r += 4
            o, d = ray_query(rng, dims, boxes)
            row = dict(dims=dims, flavor=flavor, items=first, item_count=start, ops=len(ops))
            row["probe"] = f"{vec(probe_lo)}, {vec(probe_hi)}, {vec(c)}, {number(r)}, {vec(o)}, {vec(d)}"
            total = 90
            for step in range(total):
                phase = step * 3 // total if kind >= 3 else 1
                # kinds 0-2 mix the edits; 3-5 fill, drain and fill again, and move boxes a little
                weights = [(6, 1, 2), (1, 6, 2), (6, 1, 2)][phase] if kind >= 3 else (4, 2, 4)
                op = rng.choices([0, 1, 2], weights)[0]
                h = rng.randrange(HANDLES)
                if op == 0:
                    box = item_box(rng, dims, flavor)
                    ok = live[h] is None
                elif op == 1:
                    box = ([ZERO] * dims, [ZERO] * dims)
                    ok = live[h] is not None
                else:
                    ok = live[h] is not None
                    if kind % 3 == 2 and ok:
                        shift = [quarter(rng, -1, 1) for _ in range(dims)]
                        box = ([a + s for a, s in zip(boxes[h][0], shift)], [a + s for a, s in zip(boxes[h][1], shift)])
                    else:
                        box = item_box(rng, dims, flavor)
                if ok:
                    if op == 0:
                        live[h], boxes[h] = True, box
                    elif op == 1:
                        live[h] = None
                    else:
                        boxes[h] = box
                alive = [i for i in range(HANDLES) if live[i]]
                box_hits = [i for i in alive if not empty(*boxes[i]) and boxes_overlap(probe_lo, probe_hi, *boxes[i])]
                ball_hits = [i for i in alive if not empty(*boxes[i]) and sphere_box(c, r, *boxes[i])]
                f, dist, tied = nearest(live, boxes, o, d, None)
                ops.append(f".{{ {op}, {h}, {vec(box[0])}, {vec(box[1])}, {flag(ok)}, {len(alive)}, {mask(box_hits)}, "
                           f"{mask(ball_hits)}, {flag(f)}, {number(dist)}, {mask(tied)} }}")
            row["op_count"] = total
            edits.append(row)

    def rows(name, kind, values):
        return f"{name} :: {kind}.[\n" + "".join(f"    {v},\n" for v in values) + "];\n"

    scene_fields = "dims, flavor, items, item_count, areas, area_count, spheres, sphere_count, segments, segment_count, triangles, triangle_count, rays, ray_count, frustums, frustum_count"
    scene_rows = [".{ " + ", ".join(str(s[k.strip()]) for k in scene_fields.split(",")) + " }" for s in scenes]
    edit_rows = [f".{{ {e['dims']}, {e['flavor']}, {e['items']}, {e['item_count']}, {e['ops']}, {e['op_count']}, {e['probe']} }}" for e in edits]

    out = """// Generated by tools/conformance/stdlib/spatial.py; do not edit.
// Expected values computed in Python independently of Extensions/Spatial, in exact fractions.
// Every input is a multiple of 1/4 (ray directions are powers of two), so float32 holds it exactly.
// Item i of a scene has the handle i * 37 + 5; answers are bit sets over the item numbers i.
// Vectors have three entries; a 2D scene leaves the third at 0.

Scene_Row :: struct {
    dims: int;
    flavor: int;
    items: int;
    item_count: int;
    areas: int;
    area_count: int;
    spheres: int;
    sphere_count: int;
    segments: int;
    segment_count: int;
    triangles: int;
    triangle_count: int;
    rays: int;
    ray_count: int;
    frustums: int;
    frustum_count: int;
}

Box_Row :: struct {
    low: [3] float64;
    high: [3] float64;
}

Area_Row :: struct {
    low: [3] float64;
    high: [3] float64;
    hits: u64;
}

Sphere_Row :: struct {
    center: [3] float64;
    radius: float64;
    hits: u64;
}

Segment_Row :: struct {
    a: [3] float64;
    b: [3] float64;
    hits: u64;
}

Triangle_Row :: struct {
    a: [3] float64;
    b: [3] float64;
    c: [3] float64;
    hits: u64;
}

// `limit` is -1 for no limit. `exact_*` is the answer when each item is its box shrunk by a quarter on
// every side (to its middle where narrower than half). `tied` has every item at the nearest distance.
Ray_Row :: struct {
    origin: [3] float64;
    direction: [3] float64;
    limit: float64;
    found: bool;
    distance: float64;
    tied: u64;
    exact_found: bool;
    exact_distance: float64;
    exact_tied: u64;
}

// `maybe` is every item the six clip planes do not rule out, `exact` those that truly meet the view
// volume, `ties` the items a plane touches exactly, which rounding decides.
Frustum_Row :: struct {
    matrix: [16] float64;
    maybe: u64;
    exact: u64;
    ties: u64;
}

// kind 0 insert, 1 delete, 2 move; then the answers after it. `ok` is whether it succeeded.
Op_Row :: struct {
    kind: int;
    handle: int;
    low: [3] float64;
    high: [3] float64;
    ok: bool;
    count: int;
    box_hits: u64;
    ball_hits: u64;
    ray_found: bool;
    ray_distance: float64;
    ray_tied: u64;
}

Edit_Row :: struct {
    dims: int;
    flavor: int;
    items: int;
    item_count: int;
    ops: int;
    op_count: int;
    probe_low: [3] float64;
    probe_high: [3] float64;
    center: [3] float64;
    radius: float64;
    ray_origin: [3] float64;
    ray_direction: [3] float64;
}

"""
    out += rows("SCENES", "Scene_Row", scene_rows) + "\n"
    out += rows("ITEMS", "Box_Row", items) + "\n"
    out += rows("AREAS", "Area_Row", areas) + "\n"
    out += rows("SPHERES", "Sphere_Row", spheres) + "\n"
    out += rows("SEGMENTS", "Segment_Row", segments) + "\n"
    out += rows("TRIANGLES", "Triangle_Row", triangles) + "\n"
    out += rows("RAYS", "Ray_Row", rays) + "\n"
    out += rows("FRUSTUMS", "Frustum_Row", frustums) + "\n"
    out += rows("EDITS", "Edit_Row", edit_rows) + "\n"
    out += rows("OPS", "Op_Row", ops)
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[1])
    parser.add_argument("--output", type=Path, help="the file to write (default: target/spatial-conformance/expected.jai)")
    path = parser.parse_args().output or output_dir("spatial-conformance", "expected.jai")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(generate(), newline="\n", encoding="utf-8")
    print(path)


if __name__ == "__main__":
    main()
