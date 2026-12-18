// GJK distance and EPA penetration depth between convex "cores": a point, a segment or a set of
// world-space vertices, each optionally rounded by a radius. A sphere is a rounded point and a
// capsule a rounded segment, so one pair of routines serves every convex combination.
#scope_module

// What kind of core a convex shape has.
Core_Kind :: enum u8 {
    POINT;
    SEGMENT;
    POLY;
}

// A convex core in world space. For a POLY, `verts` views a caller's buffer.
Core :: struct {
    kind: Core_Kind;
    p0: Vec3;
    p1: Vec3;
    verts: [] Vec3;
    radius: float;
    offset: Vec3; // added to every point: a core moved without touching its vertices
}

// The vertex farthest along `dir`.
core_support :: (c: *Core, dir: Vec3) -> Vec3 {
    if c.kind == .POINT return c.p0 + c.offset;
    if c.kind == .SEGMENT return ifx dot(dir, c.p1 - c.p0) > 0 then c.p1 + c.offset else c.p0 + c.offset;

    best := c.verts[0];
    best_d := dot(best, dir);

    for i: 1..c.verts.count - 1 {
        d := dot(c.verts[i], dir);
        if d > best_d {
            best_d = d;
            best = c.verts[i];
        }
    }

    return best + c.offset;
}

// The world-space core of convex shape `s` placed at `pos`, `rot`. Polyhedron vertices are written
// into `buffer`.
make_core :: (s: *Shape, pos: Vec3, rot: Quat, buffer: *[MAX_POLY_VERTS] Vec3) -> Core {
    c: Core;
    c.radius = 0;

    if s.type == {
        case .SPHERE;
            c.kind = .POINT;
            c.p0 = pos;
            c.radius = s.radius;
        case .CAPSULE;
            c.kind = .SEGMENT;
            axis := rot * .{ 0, s.half_height, 0 };

            c.p0 = pos - axis;
            c.p1 = pos + axis;
            c.radius = s.radius;
        case;
            c.kind = .POLY;
            for v, i: s.poly.verts buffer.*[i] = pos + rot * v;

            c.verts = .{ s.poly.verts.count, buffer.data };
    }

    return c;
}

// The core of a triangle given by world-space corners.
make_triangle_core :: (a: Vec3, b: Vec3, c: Vec3, buffer: *[MAX_POLY_VERTS] Vec3) -> Core {
    buffer.*[0] = a;
    buffer.*[1] = b;
    buffer.*[2] = c;
    return .{ kind = .POLY, verts = .{ 3, buffer.data } };
}

// A vertex of the Minkowski difference with the points on each core it came from.
Simplex_Vertex :: struct {
    w: Vec3;
    a: Vec3;
    b: Vec3;
}

// Up to four vertices.
Simplex :: struct {
    v: [4] Simplex_Vertex;
    count: s32;
}

// What `gjk` found.
Gjk_Result :: struct {
    intersect: bool;
    distance: float;
    point_a: Vec3; // closest points when apart
    point_b: Vec3;
    simplex: Simplex;
}

// The Minkowski-difference vertex of `a` and `b` along `dir`.
minkowski :: (a: *Core, b: *Core, dir: Vec3) -> Simplex_Vertex {
    pa := core_support(a, dir);
    pb := core_support(b, -dir);
    return .{ pa - pb, pa, pb };
}

// Distance between two cores (ignoring their radii), or that they intersect.
gjk :: (a: *Core, b: *Core) -> Gjk_Result {
    result: Gjk_Result;
    s: Simplex;

    dir := Vec3.{ 1, 0, 0 };

    s.v[0] = minkowski(a, b, dir);
    s.count = 1;

    closest := s.v[0].w;
    if vlen2(closest) < EPSILON * EPSILON {
        result.intersect = true;
        result.simplex = s;
        return result;
    }

    for 0..63 {
        dir = -closest;
        w := minkowski(a, b, dir);

        // Converged when the new support point makes no progress towards the origin.
        if dot(w.w, dir) - dot(closest, dir) < 0.000001 * max(1.0, vlen2(closest)) break;

        dup := false;
        for k: 0..s.count - 1 if vlen2(s.v[k].w - w.w) < 0.0000000001 dup = true;
        if dup break;

        s.v[s.count] = w;
        s.count += 1;

        inside: bool;
        closest, inside = reduce_simplex(*s);

        if inside {
            result.intersect = true;
            result.simplex = s;
            return result;
        }

        if vlen2(closest) < EPSILON * EPSILON {
            result.intersect = true;
            result.simplex = s;
            return result;
        }
    }

    // Recompute the witness points from the final simplex.
    closest, _ = reduce_simplex(*s);
    result.distance = vlen(closest);
    result.simplex = s;

    wa := Vec3.{};
    wb := Vec3.{};
    weights := simplex_weights(*s, closest);

    for k: 0..s.count - 1 {
        wa += s.v[k].a * weights[k];
        wb += s.v[k].b * weights[k];
    }

    result.point_a = wa;
    result.point_b = wb;

    return result;
}

// Barycentric weights of `p` on the simplex's vertices (p is already on the simplex).
simplex_weights :: (s: *Simplex, p: Vec3) -> [4] float {
    w: [4] float;

    if s.count == 1 {
        w[0] = 1;
    } else if s.count == 2 {
        e := s.v[1].w - s.v[0].w;
        t := clamp(dot(p - s.v[0].w, e) / max(dot(e, e), 0.000000000001), 0, 1);
        w[0] = 1 - t;
        w[1] = t;
    } else {
        w = triangle_weights(s.v[0].w, s.v[1].w, s.v[2].w, p);
    }

    return w;
}

// Barycentric coordinates of `p` projected onto triangle `a b c`.
triangle_weights :: (a: Vec3, b: Vec3, c: Vec3, p: Vec3) -> [4] float {
    v0 := b - a;
    v1 := c - a;
    v2 := p - a;
    d00 := dot(v0, v0);
    d01 := dot(v0, v1);
    d11 := dot(v1, v1);
    d20 := dot(v2, v0);
    d21 := dot(v2, v1);
    denom := d00 * d11 - d01 * d01;

    w: [4] float;

    if abs(denom) < 0.000000000001 {
        w[0] = 1;
        return w;
    }

    v := (d11 * d20 - d01 * d21) / denom;
    u := (d00 * d21 - d01 * d20) / denom;

    w[1] = v;
    w[2] = u;
    w[0] = 1 - v - u;

    return w;
}

// Reduces the simplex to the face, edge or vertex closest to the origin and returns that point.
// The bool is true when a tetrahedron holds the origin.
reduce_simplex :: (s: *Simplex) -> Vec3, bool {
    if s.count == 1 return s.v[0].w, false;

    if s.count == 2 {
        a := s.v[0].w;
        b := s.v[1].w;
        e := b - a;
        t := dot(-a, e) / max(dot(e, e), 0.000000000001);

        if t <= 0 {
            s.count = 1;
            return a, false;
        }

        if t >= 1 {
            s.v[0] = s.v[1];
            s.count = 1;
            return b, false;
        }

        return a + e * t, false;
    }

    if s.count == 3 {
        p := closest_on_triangle_to_origin(s, 0, 1, 2);
        return p, false;
    }

    // Tetrahedron: find the faces the origin is outside of and keep the closest.
    faces := s32.[0, 1, 2, 3, 0, 2, 3, 1, 0, 3, 1, 2, 1, 3, 2, 0];
    best_d := FLT_BIG;
    best: Simplex;
    best_p: Vec3;
    outside_any := false;

    for f: 0..3 {
        ia := faces[f * 4];
        ib := faces[f * 4 + 1];
        ic := faces[f * 4 + 2];
        id := faces[f * 4 + 3];
        a := s.v[ia].w;
        n := cross(s.v[ib].w - a, s.v[ic].w - a);
        side_o := dot(n, -a);
        side_d := dot(n, s.v[id].w - a);

        if side_o * side_d < 0 || abs(side_d) < 0.0000000001 {
            tri: Simplex;
            tri.v[0] = s.v[ia];
            tri.v[1] = s.v[ib];
            tri.v[2] = s.v[ic];
            tri.count = 3;
            p := closest_on_triangle_to_origin(*tri, 0, 1, 2);
            d := vlen2(p);

            if d < best_d {
                best_d = d;
                best = tri;
                best_p = p;
                outside_any = true;
            }
        }
    }

    if !outside_any return .{}, true;

    s.* = best;

    return best_p, false;
}

// The point of triangle `ia ib ic` of the simplex closest to the origin; reduces the simplex
// to the part of the triangle that point lies on (kept in the first slots).
closest_on_triangle_to_origin :: (s: *Simplex, ia: s32, ib: s32, ic: s32) -> Vec3 {
    a := s.v[ia];
    b := s.v[ib];
    c := s.v[ic];
    ab := b.w - a.w;
    ac := c.w - a.w;
    ap := -a.w;

    d1 := dot(ab, ap);
    d2 := dot(ac, ap);

    if d1 <= 0 && d2 <= 0 {
        s.v[0] = a;
        s.count = 1;
        return a.w;
    }

    bp := -b.w;
    d3 := dot(ab, bp);
    d4 := dot(ac, bp);

    if d3 >= 0 && d4 <= d3 {
        s.v[0] = b;
        s.count = 1;
        return b.w;
    }

    vc := d1 * d4 - d3 * d2;
    if vc <= 0 && d1 >= 0 && d3 <= 0 {
        v := d1 / (d1 - d3);

        s.v[0] = a;
        s.v[1] = b;
        s.count = 2;

        return a.w + ab * v;
    }

    cp := -c.w;
    d5 := dot(ab, cp);
    d6 := dot(ac, cp);

    if d6 >= 0 && d5 <= d6 {
        s.v[0] = c;
        s.count = 1;
        return c.w;
    }

    vb := d5 * d2 - d1 * d6;
    if vb <= 0 && d2 >= 0 && d6 <= 0 {
        w := d2 / (d2 - d6);

        s.v[0] = a;
        s.v[1] = c;
        s.count = 2;

        return a.w + ac * w;
    }

    va := d3 * d6 - d5 * d4;
    if va <= 0 && (d4 - d3) >= 0 && (d5 - d6) >= 0 {
        w := (d4 - d3) / ((d4 - d3) + (d5 - d6));

        s.v[0] = b;
        s.v[1] = c;
        s.count = 2;

        return b.w + (c.w - b.w) * w;
    }

    denom := 1 / (va + vb + vc);
    v := vb * denom;
    w := vc * denom;

    s.v[0] = a;
    s.v[1] = b;
    s.v[2] = c;
    s.count = 3;

    return a.w + ab * v + ac * w;
}

EPA_MAX_VERTS :: 96;
EPA_MAX_FACES :: 192;

// A triangle of the EPA polytope.
Epa_Face :: struct {
    i: [3] s32;
    normal: Vec3;
    dist: float;
    alive: bool;
}

// What `epa` found: the direction from core a to core b to push them apart along, and how far.
Epa_Result :: struct {
    ok: bool;
    normal: Vec3; // from a towards b
    depth: float;
    point_a: Vec3;
    point_b: Vec3;
}

// Penetration depth of two intersecting cores (ignoring radii) by expanding the polytope that
// the GJK simplex started.
epa :: (a: *Core, b: *Core, start: Simplex) -> Epa_Result {
    res: Epa_Result;
    verts: [EPA_MAX_VERTS] Simplex_Vertex;
    faces: [EPA_MAX_FACES] Epa_Face;
    nv: s32 = 0;
    nf: s32 = 0;

    // Complete the simplex to a tetrahedron around the origin.
    s := start;
    dirs := Vec3.[.{ 1, 0, 0 }, .{ -1, 0, 0 }, .{ 0, 1, 0 }, .{ 0, -1, 0 }, .{ 0, 0, 1 }, .{ 0, 0, -1 }];

    k := 0;

    while s.count < 4 && k < 6 {
        // Prefer a direction that grows the simplex's dimension.
        w := minkowski(a, b, dirs[k]);

        k += 1;

        far_enough := true;
        for i: 0..s.count - 1 if vlen2(s.v[i].w - w.w) < 0.000001 far_enough = false;
        if !far_enough continue;

        if s.count == 3 {
            n := cross(s.v[1].w - s.v[0].w, s.v[2].w - s.v[0].w);
            if abs(dot(n, w.w - s.v[0].w)) < 0.0000001 continue;
        } else if s.count == 2 {
            e := s.v[1].w - s.v[0].w;
            if vlen2(cross(e, w.w - s.v[0].w)) < 0.0000001 continue;
        }

        s.v[s.count] = w;
        s.count += 1;
    }

    if s.count < 4 return res;

    memcpy(verts.data, s.v.data, 4 * size_of(Simplex_Vertex));

    nv = 4;

    // Orient so face normals point away from the tetrahedron's interior point.
    interior := (s.v[0].w + s.v[1].w + s.v[2].w + s.v[3].w) * 0.25;
    tri := s32.[0, 1, 2, 0, 3, 1, 0, 2, 3, 1, 3, 2];

    for f: 0..3 {
        face := make_epa_face(verts, tri[f * 3], tri[f * 3 + 1], tri[f * 3 + 2], interior);
        faces[nf] = face;
        nf += 1;
    }

    for 0..63 {
        // The face closest to the origin.
        best := -1;
        best_d := FLT_BIG;

        for f: 0..nf - 1 if faces[f].alive && faces[f].dist < best_d {
            best_d = faces[f].dist;
            best = f;
        }

        if best < 0 return res;

        face := faces[best];
        w := minkowski(a, b, face.normal);
        progress := dot(w.w, face.normal) - face.dist;

        if progress < 0.00001 || nv >= EPA_MAX_VERTS - 1 || nf >= EPA_MAX_FACES - 8 {
            wt := triangle_weights(verts[face.i[0]].w, verts[face.i[1]].w, verts[face.i[2]].w, face.normal * face.dist);

            res.ok = true;
            res.normal = face.normal;
            res.depth = face.dist;

            for q: 0..2 {
                res.point_a += verts[face.i[q]].a * wt[q];
                res.point_b += verts[face.i[q]].b * wt[q];
            }

            return res;
        }

        verts[nv] = w;
        new_v := nv;

        nv += 1;

        // Remove the faces that see the new vertex; keep the horizon edges.
        horizon: [64] s32;
        nh := 0;

        for f: 0..nf - 1 {
            if !faces[f].alive continue;
            if dot(faces[f].normal, w.w) - faces[f].dist <= 0.0000001 continue;

            faces[f].alive = false;

            for e: 0..2 {
                u := faces[f].i[e];
                v := faces[f].i[(e + 1) % 3];

                // The edge is on the horizon unless another dying face has it reversed; edges are
                // toggled in the list so shared ones cancel.
                found := -1;

                for h: 0..nh - 1 if horizon[h * 2] == v && horizon[h * 2 + 1] == u {
                    found = h;
                    break;
                }

                if found >= 0 {
                    horizon[found * 2] = horizon[(nh - 1) * 2];
                    horizon[found * 2 + 1] = horizon[(nh - 1) * 2 + 1];
                    nh -= 1;
                } else if nh < 32 {
                    horizon[nh * 2] = u;
                    horizon[nh * 2 + 1] = v;
                    nh += 1;
                }
            }
        }

        for h: 0..nh - 1 {
            faces[nf] = make_epa_face(verts, horizon[h * 2], horizon[h * 2 + 1], new_v, interior);
            nf += 1;
        }
    }

    // Out of iterations: use the best face found.
    best := -1;
    best_d := FLT_BIG;

    for f: 0..nf - 1 if faces[f].alive && faces[f].dist < best_d {
        best_d = faces[f].dist;
        best = f;
    }

    if best >= 0 {
        face := faces[best];
        wt := triangle_weights(verts[face.i[0]].w, verts[face.i[1]].w, verts[face.i[2]].w, face.normal * face.dist);

        res.ok = true;
        res.normal = face.normal;
        res.depth = face.dist;

        for q: 0..2 {
            res.point_a += verts[face.i[q]].a * wt[q];
            res.point_b += verts[face.i[q]].b * wt[q];
        }
    }

    return res;
}

// A face on vertices `i j k`, wound so its normal points away from `interior`.
make_epa_face :: (verts: [] Simplex_Vertex, i: s32, j: s32, k: s32, interior: Vec3) -> Epa_Face {
    f: Epa_Face;
    f.alive = true;
    f.i[0] = i;
    f.i[1] = j;
    f.i[2] = k;

    a := verts[i].w;
    n := cross(verts[j].w - a, verts[k].w - a);
    l := vlen(n);

    if l < 0.0000000001 {
        f.alive = false;
        f.dist = FLT_BIG;
        return f;
    }

    n = n * (1 / l);
    d := dot(n, a);

    if dot(n, interior - a) > 0 {
        n = -n;
        d = -d;
        f.i[1] = k;
        f.i[2] = j;
    }

    f.normal = n;
    f.dist = max(d, 0);

    return f;
}

// Whether two convex cores (with their radii) overlap.
cores_overlap :: (a: *Core, b: *Core) -> bool {
    g := gjk(a, b);
    return g.intersect || g.distance <= a.radius + b.radius;
}
