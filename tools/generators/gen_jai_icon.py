#!/usr/bin/env python3
"""Generate the vector data of the Jai file icon from the logo drawn in the VS Code extension.

The logo's filled outline (`editors/vscode/images/jai-file-dark.svg`, the first path) is a closed run of cubic
Bezier curves inside a rotated group. The generator flattens the curves, applies the rotation, fits the result
into the 16 unit grid of `Extensions/UI` icons, simplifies it, and splits it into convex pieces, since the UI
fills only convex polygons. `stdlib/Extensions/UI/icon_jai_data.jai` holds the pieces.

    python3 tools/generators/gen_jai_icon.py            # write the file
    python3 tools/generators/gen_jai_icon.py --check    # fail if the checked-in file differs
"""

import math
import re
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT
from generators.jai_codegen import emit_generated, generator_parser

OUTPUTS = ["stdlib/Extensions/UI/icon_jai_data.jai"]
FORMATTED = True

SOURCE = "editors/vscode/images/jai-file-dark.svg"
HEIGHT = 14.5  # grid units the logo spans from top to bottom, centred in the 16 unit box
STEPS = 16  # line segments per curve before simplifying
TOLERANCE = 0.02  # grid units the simplified outline may stray from the curves
MAX_POINTS = 32  # most corners one piece may have; the drawing code keeps them in a fixed buffer


def read_outline(svg):
    """The corners of the logo's filled path after the group's rotation, in SVG units."""
    path = re.search(r'<path d="([^"]+)"[^>]*fill="oklch', svg).group(1)
    rotation = re.search(r"rotate\(([-\d.]+) ([-\d.]+) ([-\d.]+)\)", svg)
    angle, cx, cy = (float(v) for v in rotation.groups())
    assert re.fullmatch(r"[MC\d.\s,e-]+", path), "only M and C commands are read"
    numbers = [float(v) for v in re.findall(r"-?\d+(?:\.\d+)?(?:e-?\d+)?", path)]
    assert path.startswith("M") and (len(numbers) - 2) % 6 == 0
    points = [(numbers[0], numbers[1])]
    for i in range(2, len(numbers), 6):
        p0, (p1, p2, p3) = points[-1], [(numbers[i + j], numbers[i + j + 1]) for j in (0, 2, 4)]
        for step in range(1, STEPS + 1):
            t = step / STEPS
            u = 1 - t
            points.append(tuple(u ** 3 * p0[k] + 3 * u * u * t * p1[k] + 3 * u * t * t * p2[k] + t ** 3 * p3[k] for k in (0, 1)))
    sin, cos = math.sin(math.radians(angle)), math.cos(math.radians(angle))
    return [(cx + (x - cx) * cos - (y - cy) * sin, cy + (x - cx) * sin + (y - cy) * cos) for x, y in points]


def fit(points):
    """`points` scaled to span `HEIGHT` grid units and centred in the 16 unit box."""
    xs, ys = [p[0] for p in points], [p[1] for p in points]
    scale = HEIGHT / (max(ys) - min(ys))
    ox, oy = 8 - (max(xs) + min(xs)) / 2 * scale, 8 - (max(ys) + min(ys)) / 2 * scale
    return [(x * scale + ox, y * scale + oy) for x, y in points]


def cross(o, a, b):
    return (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])


def area(poly):
    n = len(poly)
    return sum(poly[i][0] * poly[(i + 1) % n][1] - poly[(i + 1) % n][0] * poly[i][1] for i in range(n)) / 2


def simplify(points, tolerance):
    """Ramer-Douglas-Peucker on a closed outline, split at the corner farthest from the first."""
    def run(chain):
        a, b = chain[0], chain[-1]
        length = math.dist(a, b) or 1
        far, index = max(((abs(cross(a, b, p)) / length, i) for i, p in enumerate(chain[1:-1], 1)), default=(0, 0))
        if far <= tolerance:
            return [a, b]
        return run(chain[:index + 1])[:-1] + run(chain[index:])

    ring = points[:-1] if points[0] == points[-1] else points
    split = max(range(len(ring)), key=lambda i: math.dist(ring[0], ring[i]))
    return run(ring[:split + 1])[:-1] + run(ring[split:] + [ring[0]])[:-1]


def inside(p, a, b, c):
    return cross(a, b, p) >= 0 and cross(b, c, p) >= 0 and cross(c, a, p) >= 0


def triangulate(poly):
    """Ear clipping of a simple polygon, returned as index triples that run counter-clockwise."""
    indices = list(range(len(poly)))
    if area(poly) < 0:
        indices.reverse()
    triangles = []
    for _ in range(len(poly)):
        if len(indices) == 3:
            break
        for k in range(len(indices)):
            i, j, n = indices[k - 1], indices[k], indices[(k + 1) % len(indices)]
            if cross(poly[i], poly[j], poly[n]) <= 1e-12:
                continue
            if any(inside(poly[m], poly[i], poly[j], poly[n]) for m in indices if m not in (i, j, n)):
                continue
            triangles.append([i, j, n])
            del indices[k]
            break
        else:
            raise SystemExit("the outline is not a simple polygon")
    triangles.append(indices)
    return triangles


def convex(piece, points):
    n = len(piece)
    return all(cross(points[piece[i]], points[piece[(i + 1) % n]], points[piece[(i + 2) % n]]) >= -1e-9 for i in range(n))


def join(p, q):
    """The polygon `p` and `q` make along an edge they share (both run counter-clockwise), or None."""
    n, m = len(p), len(q)
    for i in range(n):
        for j in range(m):
            if q[j] == p[(i + 1) % n] and q[(j + 1) % m] == p[i]:
                # p runs u v; q runs v u. Walk p from v round to u, then q past u up to just before v.
                return [p[(i + 1 + k) % n] for k in range(n)] + [q[(j + 2 + k) % m] for k in range(m - 2)]
    return None


def merge(triangles, points):
    """Join pieces that share an edge while the union stays convex (Hertel-Mehlhorn)."""
    pieces = triangles
    for _ in range(len(triangles)):
        for a in range(len(pieces)):
            merged = next(((b, joined) for b in range(a + 1, len(pieces))
                           if (joined := join(pieces[a], pieces[b])) and len(joined) <= MAX_POINTS and convex(joined, points)), None)
            if merged:
                pieces[a] = merged[1]
                del pieces[merged[0]]
                break
        else:
            return pieces
    return pieces


def render(pieces, points):
    sizes = ", ".join(str(len(p)) for p in pieces)
    corners = ",\n".join(f"    .{{ {points[i][0]:.3f}, {points[i][1]:.3f} }}" for p in pieces for i in p)
    return (
        f"// Generated by tools/generators/gen_jai_icon.py from {SOURCE}. Do not edit.\n"
        "#scope_module\n\n"
        "// The corners of each convex piece of the Jai logo on the 16 unit icon grid.\n"
        f"JAI_ICON_SIZES :: u8.[{sizes}];\n\n"
        f"JAI_ICON_CORNERS :: Vec2.[\n{corners}\n];\n"
    )


def generate():
    outline = simplify(fit(read_outline((ROOT / SOURCE).read_text(encoding="utf-8"))), TOLERANCE)
    outline = [(round(x, 3), round(y, 3)) for x, y in outline]
    triangles = triangulate(outline)
    assert abs(sum(area([outline[i] for i in t]) for t in triangles) - abs(area(outline))) < 1e-6
    return render(merge(triangles, outline), outline)


def main():
    args = generator_parser(__doc__).parse_args()
    emit_generated(ROOT / OUTPUTS[0], generate(), args.formatter, args.check)


if __name__ == "__main__":
    main()
