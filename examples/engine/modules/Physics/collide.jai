// The narrowphase: contact manifolds for pairs of shapes. Convex pairs of rounded shapes (spheres,
// capsules) are analytic; polyhedra (boxes, hulls, triangles) use SAT with face clipping; mixed
// pairs use GJK and EPA on the cores. Soups of triangles and compound shapes are expanded into
// pieces first.
#scope_module

MAX_POLY_FACES :: 128;
MAX_CLIP :: 288;

// Points this close outside a clip plane count as inside, so aligned faces keep their corners.
CLIP_EPS :: 0.002;

// A contact between two shapes. `separation` is negative when they overlap; speculative contacts
// have a small positive one. The impulses are kept between steps to warm start the solver.
Contact_Point :: struct {
    position: Vec3;
    separation: float;
    feature: u32;
    normal_impulse: float;
    tangent_impulse: [2] float;
    normal_speed: float; // relative speed along the normal before solving
}

// Flags of a manifold.
Manifold_Flags :: enum_flags u32 {
    TOUCHING;
    SENSOR;
    WAS_TOUCHING;
}

// The contact between one piece of body `a` and one piece of body `b`. `a` and `b` are body slots
// (the index of a `Body_Id`), `a < b`; `sub_a` and `sub_b` name the compound child or triangle.
Manifold :: struct {
    a: u32;
    b: u32;
    sub_a: u32;
    sub_b: u32;
    normal: Vec3; // from a to b
    count: s32;
    flags: Manifold_Flags;
    points: [4] Contact_Point;
}

// Orders manifolds by (a, b, sub_a, sub_b).
manifold_less :: (x: *Manifold, y: *Manifold) -> bool {
    if x.a != y.a return x.a < y.a;
    if x.b != y.b return x.b < y.b;
    if x.sub_a != y.sub_a return x.sub_a < y.sub_a;
    return x.sub_b < y.sub_b;
}

// Three-way key comparison: -1, 0 or 1.
manifold_compare :: (x: *Manifold, y: *Manifold) -> int {
    if manifold_less(x, y) return -1;
    if manifold_less(y, x) return 1;
    return 0;
}

// A shape placed in the world.
Shape_Inst :: struct {
    shape: *Shape;
    pos: Vec3;
    rot: Quat;
}

// A polyhedron in world space: vertices and face planes, with the topology of its source.
World_Poly :: struct {
    src: *Poly;
    nv: s32;
    nf: s32;
    center: Vec3;
    verts: [MAX_POLY_VERTS] Vec3;
    normals: [MAX_POLY_FACES] Vec3;
    offsets: [MAX_POLY_FACES] float;
}

// Places `poly` at `pos`, `rot`.
fill_world_poly :: (wp: *World_Poly, poly: *Poly, pos: Vec3, rot: Quat) {
    wp.src = poly;
    wp.nv = cast(s32) poly.verts.count;
    wp.nf = cast(s32) poly.face_normal.count;

    c := Vec3.{};

    for v, i: poly.verts {
        p := pos + rot * v;
        wp.verts[i] = p;
        c += p;
    }

    wp.center = c * (1 / cast(float) wp.nv);

    for n, f: poly.face_normal {
        wn := rot * n;
        wp.normals[f] = wn;
        wp.offsets[f] = dot(wn, pos) + poly.face_offset[f];
    }
}

// Places a triangle as a two-faced polyhedron.
fill_triangle_poly :: (wp: *World_Poly, topology: *Poly, a: Vec3, b: Vec3, c: Vec3) {
    wp.src = topology;
    wp.nv = 3;
    wp.nf = 2;
    wp.verts[0] = a;
    wp.verts[1] = b;
    wp.verts[2] = c;
    wp.center = (a + b + c) * (1.0 / 3.0);

    n := vnorm(cross(b - a, c - a));

    wp.normals[0] = n;
    wp.normals[1] = -n;
    wp.offsets[0] = dot(n, a);
    wp.offsets[1] = -dot(n, a);
}

// A manifold point being clipped.
Clip_Point :: struct {
    p: Vec3;
    id: u32;
}

// Adds a point to a manifold if there is room.
add_point :: (m: *Manifold, pos: Vec3, sep: float, feature: u32) {
    if m.count >= 4 return;
    m.points[m.count] = .{ position = pos, separation = sep, feature = feature };
    m.count += 1;
}

// Sphere against sphere: `center_b - center_a` with the radii.
rounded_pair_point :: (m: *Manifold, ca: Vec3, ra: float, cb: Vec3, rb: float, margin: float, feature: u32) -> bool {
    d := cb - ca;
    dist := vlen(d);
    sep := dist - ra - rb;

    if sep > margin return false;

    n := ifx dist > EPSILON then d * (1 / dist) else Vec3.{ 0, 1, 0 };
    if m.count == 0 m.normal = n;

    pa := ca + n * ra;
    pb := cb - n * rb;

    add_point(m, (pa + pb) * 0.5, sep, feature);

    return true;
}

// The closest points between segments p1-q1 and p2-q2, with their parameters (Ericson).
closest_segments :: (p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> Vec3, Vec3, float, float {
    d1 := q1 - p1;
    d2 := q2 - p2;
    r := p1 - p2;
    a := dot(d1, d1);
    e := dot(d2, d2);
    f := dot(d2, r);

    s: float;
    t: float;

    if a <= EPSILON && e <= EPSILON return p1, p2, 0, 0;

    if a <= EPSILON {
        t = clamp(f / e, 0, 1);
    } else {
        c := dot(d1, r);

        if e <= EPSILON {
            s = clamp(-c / a, 0, 1);
        } else {
            b := dot(d1, d2);
            denom := a * e - b * b;

            if denom > 0.0000001 * a * e s = clamp((b * f - c * e) / denom, 0, 1);
            else s = 0;

            t = (b * s + f) / e;

            if t < 0 {
                t = 0;
                s = clamp(-c / a, 0, 1);
            } else if t > 1 {
                t = 1;
                s = clamp((b - c) / a, 0, 1);
            }
        }
    }

    return p1 + d1 * s, p2 + d2 * t, s, t;
}

// Sphere and capsule pairs, in closed form. `a` and `b` are each a sphere or a capsule.
collide_rounded :: (a: Shape_Inst, b: Shape_Inst, margin: float, m: *Manifold) -> bool {
    sa := a.shape;
    sb := b.shape;

    if sa.type == .SPHERE && sb.type == .SPHERE return rounded_pair_point(m, a.pos, sa.radius, b.pos, sb.radius, margin, 0);

    if sa.type == .CAPSULE && sb.type == .CAPSULE {
        axis_a := a.rot * .{ 0, sa.half_height, 0 };
        axis_b := b.rot * .{ 0, sb.half_height, 0 };
        p1 := a.pos - axis_a;
        q1 := a.pos + axis_a;
        p2 := b.pos - axis_b;
        q2 := b.pos + axis_b;
        ra := sa.radius;
        rb := sb.radius;

        d1 := q1 - p1;
        d2 := q2 - p2;
        parallel := vlen2(cross(d1, d2)) < 0.00001 * vlen2(d1) * vlen2(d2);

        if parallel && vlen2(d1) > EPSILON {
            // Two contacts at the ends of the overlap, so a capsule lying on another is stable.
            len2 := vlen2(d1);
            t0 := dot(p2 - p1, d1) / len2;
            t1 := dot(q2 - p1, d1) / len2;
            lo := max(0, min(t0, t1));
            hi := min(1, max(t0, t1));

            if lo <= hi {
                n_count := 0;

                for k: 0..1 {
                    t := ifx k == 0 then lo else hi;
                    ca := p1 + d1 * t;
                    cb := closest_point(Segment3.{ p2, q2 }, ca);
                    ok := rounded_pair_point(m, ca, ra, cb, rb, margin, cast(u32) k);

                    if ok n_count += 1;
                }

                return n_count > 0;
            }
        }

        ca, cb, _, _ := closest_segments(p1, q1, p2, q2);

        return rounded_pair_point(m, ca, ra, cb, rb, margin, 0);
    }

    // Capsule against sphere.
    if sa.type == .CAPSULE {
        axis_a := a.rot * .{ 0, sa.half_height, 0 };
        ca := closest_point(Segment3.{ a.pos - axis_a, a.pos + axis_a }, b.pos);
        return rounded_pair_point(m, ca, sa.radius, b.pos, sb.radius, margin, 0);
    }

    axis_b := b.rot * .{ 0, sb.half_height, 0 };
    cb := closest_point(Segment3.{ b.pos - axis_b, b.pos + axis_b }, a.pos);

    return rounded_pair_point(m, a.pos, sa.radius, cb, sb.radius, margin, 0);
}

// What `point_vs_poly` found.
Point_Contact :: struct {
    hit: bool;
    normal: Vec3; // from the point's sphere towards the polyhedron
    separation: float;
    position: Vec3;
}

// A sphere of `radius` at `center` against a polyhedron core.
point_vs_poly :: (center: Vec3, radius: float, poly: *Core, margin: float) -> Point_Contact {
    pc := Core.{ kind = .POINT, p0 = center };
    g := gjk(*pc, poly);
    r: Point_Contact;

    if !g.intersect && g.distance > EPSILON {
        sep := g.distance - radius;
        if sep > margin return r;

        n := (g.point_b - g.point_a) * (1 / g.distance);

        r.hit = true;
        r.normal = n;
        r.separation = sep;
        r.position = (g.point_a + n * radius + g.point_b) * 0.5;

        return r;
    }

    e := epa(*pc, poly, g.simplex);

    r.hit = true;

    if e.ok {
        r.normal = e.normal;
        r.separation = -(e.depth + radius);
        r.position = (center + e.normal * radius + e.point_b) * 0.5;
    } else {
        r.normal = .{ 0, 1, 0 };
        r.separation = -radius;
        r.position = center;
    }

    return r;
}

// A sphere or capsule `rounded` against a polyhedron core `poly`. The manifold's normal points
// from the rounded shape to the polyhedron.
collide_rounded_poly :: (rounded: *Shape, rpos: Vec3, rrot: Quat, poly: *Core, margin: float, m: *Manifold) -> bool {
    if rounded.type == .SPHERE {
        pcn := point_vs_poly(rpos, rounded.radius, poly, margin);
        if !pcn.hit return false;

        m.normal = pcn.normal;
        add_point(m, pcn.position, pcn.separation, 0);

        return true;
    }

    axis := rrot * .{ 0, rounded.half_height, 0 };
    p0 := rpos - axis;
    p1 := rpos + axis;
    seg := Core.{ kind = .SEGMENT, p0 = p0, p1 = p1 };

    g := gjk(*seg, poly);
    interior: Vec3;
    have_interior := false;

    if g.intersect {
        e := epa(*seg, poly, g.simplex);
        if e.ok {
            interior = e.point_a;
            have_interior = true;
        }
    } else {
        interior = g.point_a;
        have_interior = true;
    }

    c0 := point_vs_poly(p0, rounded.radius, poly, margin);
    c1 := point_vs_poly(p1, rounded.radius, poly, margin);
    c2: Point_Contact;

    if have_interior {
        len := vlen(p1 - p0);
        if vlen(interior - p0) > len * 0.02 + 0.0001 && vlen(interior - p1) > len * 0.02 + 0.0001 {
            c2 = point_vs_poly(interior, rounded.radius, poly, margin);
        }
    }

    // The deepest contact sets the normal.
    best := -1;
    best_sep := FLT_BIG;
    cs := Point_Contact.[c0, c1, c2];

    for c, i: cs if c.hit && c.separation < best_sep {
        best_sep = c.separation;
        best = i;
    }

    if best < 0 return false;

    m.normal = cs[best].normal;

    for c, i: cs if c.hit {
        // Skip a contact on the other side of a thin feature (normal turned against the best).
        if dot(c.normal, m.normal) < 0.2 && i != best continue;
        add_point(m, c.position, c.separation, cast(u32) i);
    }

    return m.count > 0;
}

// The separation of polyhedron `b` from the faces of `a`: how far in front of the best face of
// `a` the nearest vertex of `b` is. Positive means a separating plane exists.
query_face_separation :: (a: *World_Poly, b: *World_Poly) -> float, s32 {
    best := -FLT_BIG;
    best_face: s32 = 0;

    for f: 0..a.nf - 1 {
        n := a.normals[f];
        lowest := FLT_BIG;

        for v: 0..b.nv - 1 lowest = min(lowest, dot(n, b.verts[v]));

        sep := lowest - a.offsets[f];
        if sep > best {
            best = sep;
            best_face = f;
        }
    }

    return best, best_face;
}

// Whether the arcs `a`-`b` and `c`-`d` (face normals around two edges) cross on the unit sphere,
// which makes the pair of edges a face of the Minkowski difference.
is_minkowski_face :: (a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> bool {
    b_x_a := cross(b, a);
    d_x_c := cross(d, c);
    cba := dot(c, b_x_a);
    dba := dot(d, b_x_a);
    adc := dot(a, d_x_c);
    bdc := dot(b, d_x_c);

    return cba * dba < 0 && adc * bdc < 0 && cba * bdc > 0;
}

// Whether unit vector `u`, in the plane of `a` and `b`, lies on the shorter arc between them.
in_arc :: (a: Vec3, b: Vec3, u: Vec3) -> bool {
    n := cross(a, b);
    return dot(cross(a, u), n) >= 0 && dot(cross(u, b), n) >= 0;
}

// Contact manifold of two polyhedra by SAT with clipping. Normal from `a` to `b`.
collide_polys :: (a: *World_Poly, b: *World_Poly, margin: float, m: *Manifold) -> bool {
    sep_a, face_a := query_face_separation(a, b);
    if sep_a > margin return false;

    sep_b, face_b := query_face_separation(b, a);
    if sep_b > margin return false;

    // Edge pairs that form faces of the Minkowski difference.
    edge_sep := -FLT_BIG;
    edge_a: s32 = -1;
    edge_b: s32 = -1;
    edge_axis: Vec3;
    face_best := max(sep_a, sep_b);

    pa := a.src;
    pb := b.src;

    for ea, ia: pa.edges {
        if ea.face_b < 0 continue;

        n1 := a.normals[ea.face_a];
        n2 := a.normals[ea.face_b];
        da := a.verts[ea.b] - a.verts[ea.a];

        for eb, ib: pb.edges {
            if eb.face_b < 0 continue;

            m1 := b.normals[eb.face_a];
            m2 := b.normals[eb.face_b];

            if !is_minkowski_face(n1, n2, -m1, -m2) continue;

            db := b.verts[eb.b] - b.verts[eb.a];
            axis := cross(da, db);
            l := vlen(axis);

            if l < 0.00001 * vlen(da) * vlen(db) continue;

            // Of the two directions the cross product gives, the one inside A's arc is the axis.
            axis = axis * (1 / l);
            if !in_arc(n1, n2, axis) axis = -axis;

            sep := dot(axis, b.verts[eb.a] - a.verts[ea.a]);
            if sep > margin return false;

            if sep > edge_sep {
                edge_sep = sep;
                edge_a = cast(s32) ia;
                edge_b = cast(s32) ib;
                edge_axis = axis;
            }
        }
    }

    // Prefer faces: an edge axis must be clearly better.
    if edge_a >= 0 && edge_sep > face_best + 0.002 {
        ea := pa.edges[edge_a];
        eb := pb.edges[edge_b];
        c1, c2, _, _ := closest_segments(a.verts[ea.a], a.verts[ea.b], b.verts[eb.a], b.verts[eb.b]);

        m.normal = edge_axis;
        add_point(m, (c1 + c2) * 0.5, edge_sep, 0x80000000 | (cast(u32) edge_a << 12) | cast(u32) edge_b);

        return true;
    }

    ref_is_a := sep_a >= sep_b - 0.002;
    ref_poly := ifx ref_is_a then a else b;
    inc_poly := ifx ref_is_a then b else a;
    ref_face := ifx ref_is_a then face_a else face_b;
    nr := ref_poly.normals[ref_face];

    // The incident face: the one most opposite to the reference normal.
    inc_face: s32 = 0;
    lowest := FLT_BIG;

    for f: 0..inc_poly.nf - 1 {
        d := dot(inc_poly.normals[f], nr);
        if d < lowest {
            lowest = d;
            inc_face = f;
        }
    }

    buf0: [MAX_CLIP] Clip_Point;
    buf1: [MAX_CLIP] Clip_Point;
    src := *buf0;
    dst := *buf1;
    n_src := 0;

    istart := inc_poly.src.face_start[inc_face];
    icount := inc_poly.src.face_count[inc_face];

    for k: 0..icount - 1 {
        vi := inc_poly.src.face_index[istart + k];
        src.*[n_src] = .{ inc_poly.verts[vi], cast(u32) (vi + 1) };
        n_src += 1;
    }

    rstart := ref_poly.src.face_start[ref_face];
    rcount := ref_poly.src.face_count[ref_face];

    for k: 0..rcount - 1 {
        v0 := ref_poly.verts[ref_poly.src.face_index[rstart + k]];
        v1 := ref_poly.verts[ref_poly.src.face_index[rstart + (k + 1) % rcount]];
        side := vnorm(cross(v1 - v0, nr));
        side_d := dot(side, v0);

        n_dst := 0;

        if n_src == 0 break;

        prev := src.*[n_src - 1];
        prev_d := dot(side, prev.p) - side_d;

        for i: 0..n_src - 1 {
            cur := src.*[i];
            cur_d := dot(side, cur.p) - side_d;

            if (cur_d <= CLIP_EPS) != (prev_d <= CLIP_EPS) && n_dst < MAX_CLIP {
                t := clamp(prev_d / (prev_d - cur_d), 0, 1);
                dst.*[n_dst] = .{ prev.p + (cur.p - prev.p) * t, 0x40000000 | (cast(u32) k << 16) | ((prev.id ^ (cur.id * 31)) & 0xFFFF) };
                n_dst += 1;
            }

            if cur_d <= CLIP_EPS && n_dst < MAX_CLIP {
                dst.*[n_dst] = cur;
                n_dst += 1;
            }

            prev = cur;
            prev_d = cur_d;
        }

        tmp := src;

        src = dst;
        dst = tmp;
        n_src = n_dst;
    }

    // Keep the points at or below the reference face (within the margin).
    cand: [MAX_CLIP] Contact_Point;
    nc := 0;
    ref_offset := ref_poly.offsets[ref_face];

    for i: 0..n_src - 1 {
        p := src.*[i];
        sep := dot(nr, p.p) - ref_offset;

        if sep > margin continue;

        cand[nc] = .{ position = p.p - nr * (sep * 0.5), separation = sep, feature = p.id };
        nc += 1;
    }

    if nc == 0 return false;

    m.normal = ifx ref_is_a then nr else -nr;
    reduce_points(m, nc, cand.data);

    return true;
}

// Writes at most four of the candidate points into the manifold: the deepest, the farthest from it,
// and the two that span the largest area with those.
reduce_points :: (m: *Manifold, count: int, cand: *Contact_Point) {
    if count <= 4 {
        for i: 0..count - 1 add_point(m, cand[i].position, cand[i].separation, cand[i].feature);
        return;
    }

    chosen: [4] s32;
    deepest := 0;

    for i: 1..count - 1 if cand[i].separation < cand[deepest].separation deepest = i;

    chosen[0] = cast(s32) deepest;

    far := -1;
    far_d := -1.0;

    for i: 0..count - 1 {
        d := vlen2(cand[i].position - cand[deepest].position);
        if i != deepest && d > far_d {
            far_d = d;
            far = i;
        }
    }

    chosen[1] = cast(s32) far;

    a := cand[deepest].position;
    b := cand[far].position;
    n := m.normal;

    pos_best := -1;
    pos_area := 0.0;
    neg_best := -1;
    neg_area := 0.0;

    for i: 0..count - 1 {
        if i == deepest || i == far continue;

        area := dot(cross(b - a, cand[i].position - a), n);
        if area > pos_area {
            pos_area = area;
            pos_best = i;
        }

        if area < neg_area {
            neg_area = area;
            neg_best = i;
        }
    }

    k := 2;

    if pos_best >= 0 {
        chosen[k] = cast(s32) pos_best;
        k += 1;
    }

    if neg_best >= 0 {
        chosen[k] = cast(s32) neg_best;
        k += 1;
    }

    // Fill any remaining slots in index order.
    i := 0;
    while k < 4 && i < count {
        used := false;
        for j: 0..k - 1 if chosen[j] == i used = true;

        if !used {
            chosen[k] = cast(s32) i;
            k += 1;
        }

        i += 1;
    }

    for j: 0..k - 1 {
        c := cand[chosen[j]];
        add_point(m, c.position, c.separation, c.feature);
    }
}

// Whether the shape is a sphere or capsule.
is_rounded :: (s: *Shape) -> bool {
    return s.type == .SPHERE || s.type == .CAPSULE;
}

// One convex shape against another. The manifold normal points from `a` to `b`.
collide_convex :: (world: *Physics_World, a: Shape_Inst, b: Shape_Inst, m: *Manifold) -> bool {
    margin := world.settings.contact_margin;
    sa := a.shape;
    sb := b.shape;

    if is_rounded(sa) && is_rounded(sb) return collide_rounded(a, b, margin, m);

    if is_rounded(sa) || is_rounded(sb) {
        buf: [MAX_POLY_VERTS] Vec3;

        if is_rounded(sa) {
            core := make_core(sb, b.pos, b.rot, *buf);
            return collide_rounded_poly(sa, a.pos, a.rot, *core, margin, m);
        }

        core := make_core(sa, a.pos, a.rot, *buf);
        ok := collide_rounded_poly(sb, b.pos, b.rot, *core, margin, m);

        if ok m.normal = -m.normal;

        return ok;
    }

    wa: World_Poly;
    wb: World_Poly;

    fill_world_poly(*wa, *sa.poly, a.pos, a.rot);
    fill_world_poly(*wb, *sb.poly, b.pos, b.rot);

    return collide_polys(*wa, *wb, margin, m);
}

// A convex shape against one triangle (world-space corners). Normal from the shape to the triangle.
collide_convex_triangle :: (world: *Physics_World, a: Shape_Inst, v0: Vec3, v1: Vec3, v2: Vec3, m: *Manifold) -> bool {
    margin := world.settings.contact_margin;

    if is_rounded(a.shape) {
        tbuf: [MAX_POLY_VERTS] Vec3;
        core := make_triangle_core(v0, v1, v2, *tbuf);
        return collide_rounded_poly(a.shape, a.pos, a.rot, *core, margin, m);
    }

    wa: World_Poly;
    wt: World_Poly;

    fill_world_poly(*wa, *a.shape.poly, a.pos, a.rot);
    fill_triangle_poly(*wt, *world.tri_poly, v0, v1, v2);

    return collide_polys(*wa, *wt, margin, m);
}

// Collects the contacts of two placed shapes into `world.new_manifolds`, one manifold per pair of
// convex pieces. `ba` and `bb` are the body slots, with `ba < bb`.
collide_shapes :: (world: *Physics_World, a: Shape_Inst, sub_a: u32, b: Shape_Inst, sub_b: u32, ba: u32, bb: u32, sensor: bool) {
    if a.shape.type == .COMPOUND {
        for c, i: a.shape.children {
            inst := Shape_Inst.{ c.shape, a.pos + a.rot * c.position, a.rot * c.rotation };
            collide_shapes(world, inst, cast(u32) i + 1, b, sub_b, ba, bb, sensor);
        }

        return;
    }

    if b.shape.type == .COMPOUND {
        for c, i: b.shape.children {
            inst := Shape_Inst.{ c.shape, b.pos + b.rot * c.position, b.rot * c.rotation };
            collide_shapes(world, a, sub_a, inst, cast(u32) i + 1, ba, bb, sensor);
        }

        return;
    }

    if is_soup(a.shape) && is_soup(b.shape) return;

    m: Manifold;
    m.a = ba;
    m.b = bb;
    m.sub_a = sub_a;
    m.sub_b = sub_b;
    if sensor m.flags |= .SENSOR;

    if is_soup(a.shape) || is_soup(b.shape) {
        soup_first := is_soup(a.shape);
        soup := ifx soup_first then a else b;
        convex := ifx soup_first then b else a;

        // The convex shape's box in the soup's space.
        lp := conjugate(soup.rot) * (convex.pos - soup.pos);
        lq := conjugate(soup.rot) * convex.rot;
        local_box := inflate(shape_world_box(convex.shape, lp, lq), world.settings.contact_margin);

        start := world.tri_ids.count;
        pairs_tested: s32;

        query_triangles(soup.shape, local_box, *world.tri_ids, *pairs_tested, *world.allocs);
        world.stats.pairs_tested += pairs_tested;
        end := world.tri_ids.count;

        for k: start..end - 1 {
            tri := world.tri_ids[k];
            t0, t1, t2 := shape_triangle(soup.shape, tri);
            w0 := soup.pos + soup.rot * t0;
            w1 := soup.pos + soup.rot * t1;
            w2 := soup.pos + soup.rot * t2;

            tm := m;
            tm.count = 0;
            tm.normal = .{};
            if soup_first tm.sub_a = cast(u32) tri + 1;
            else tm.sub_b = cast(u32) tri + 1;

            if collide_convex_triangle(world, convex, w0, w1, w2, *tm) {
                // `tm.normal` points from the convex shape to the triangle.
                if soup_first tm.normal = -tm.normal;
                finish_manifold(world, *tm);
            }
        }

        world.tri_ids.count = start;

        return;
    }

    if collide_convex(world, a, b, *m) finish_manifold(world, *m);
}

// Marks a manifold touching if any point is at or below the touch threshold, and stores it.
finish_manifold :: (world: *Physics_World, m: *Manifold) {
    if m.count == 0 return;

    for i: 0..m.count - 1 if m.points[i].separation <= TOUCH_DISTANCE m.flags |= .TOUCHING;
    push(*world.new_manifolds, m.*, *world.allocs);
}

TOUCH_DISTANCE :: 0.002;
