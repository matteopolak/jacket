// The narrowphase: contact manifolds between two convex rounded polygons (see `Poly2D`). Circles,
// capsules, segments, boxes and polygons all take the same path. Two polygons use the separating
// axis theorem to pick the reference face and clip the incident face against it, giving up to
// two points with feature ids that let the solver keep its warm-start impulses from step to step.
// Circles and capsules against anything use the closest point on the other shape.

#scope_module

// One contact point. `anchor_a` and `anchor_b` point from each body's center of mass to the point
// in world orientation; the impulses are what the solver accumulated, kept for warm starting.
Manifold_Point2D :: struct {
    point: Vec2;
    anchor_a: Vec2;
    anchor_b: Vec2;
    separation: float;
    normal_impulse: float;
    tangent_impulse: float;
    max_normal_impulse: float;

    // Which pair of features produced the point; equal ids mean the same contact over time.
    id: u16;
}

// Up to two contact points that share a normal pointing from shape A to shape B.
Manifold2D :: struct {
    normal: Vec2;
    points: [2] Manifold_Point2D;
    count: s32;
}

make_feature_id :: inline (a: s32, b: s32) -> u16 {
    return cast(u16) ((a << 8) | b);
}

// Finds the edge of `p1` that `p2` is least behind, and how far apart they are along its normal.
find_max_separation :: (p1: *Poly2D, p2: *Poly2D) -> edge: s32, separation: float {
    best_index: s32 = 0;
    max_sep := -FLOAT_MAX;

    for i: 0..p1.count - 1 {
        n := p1.n[i];
        v1 := p1.v[i];
        si := FLOAT_MAX;

        for j: 0..p2.count - 1 {
            sij := dot(n, p2.v[j] - v1);
            if sij < si si = sij;
        }

        if si > max_sep {
            max_sep = si;
            best_index = xx i;
        }
    }

    return best_index, max_sep;
}

// Contact manifold for shape A at transform `xa` and shape B at `xb` (the transforms' positions
// are the bodies' centers of mass). Points further apart than `speculative` are left out.
collide_polys :: (pa: *Poly2D, xa: Xf2D, pb: *Poly2D, xb: Xf2D, speculative: float, linear_slop: float) -> Manifold2D {
    out: Manifold2D;

    // Everything below happens in A's frame.
    rel := xf_relative(xa, xb);
    b := pb.*;

    for 0..pb.count - 1 {
        b.v[it] = xf_apply(rel, pb.v[it]);
        b.n[it] = rot_apply(rel.q, pb.n[it]);
    }

    local: Manifold2D;

    if pa.count == 1 && b.count == 1 {
        local = collide_circles(pa, *b, speculative);
    } else if pa.count == 1 {
        local = collide_point_poly(pa.v[0], pa.radius, *b, speculative, false);
    } else if b.count == 1 {
        local = collide_point_poly(b.v[0], b.radius, pa, speculative, true);
    } else {
        local = collide_poly_poly(pa, *b, speculative, linear_slop);
    }

    if local.count == 0 return out;

    out.count = local.count;
    out.normal = rot_apply(xa.q, local.normal);
    d := xa.p - xb.p;

    for i: 0..local.count - 1 {
        mp := local.points[i];
        anchor_a := rot_apply(xa.q, mp.point);

        out.points[i].anchor_a = anchor_a;
        out.points[i].anchor_b = anchor_a + d;
        out.points[i].point = anchor_a + xa.p;
        out.points[i].separation = mp.separation;
        out.points[i].id = mp.id;
    }

    return out;
}

collide_circles :: (a: *Poly2D, b: *Poly2D, speculative: float) -> Manifold2D {
    out: Manifold2D;
    d := b.v[0] - a.v[0];
    n, dist := split_length(d);

    if dist == 0 n = .{ 0, 1 };

    sep := dist - a.radius - b.radius;
    if sep > speculative return out;

    ca := a.v[0] + n * a.radius;
    cb := b.v[0] - n * b.radius;

    out.normal = n;
    out.count = 1;
    out.points[0].point = (ca + cb) * 0.5;
    out.points[0].separation = sep;
    out.points[0].id = 0;

    return out;
}

// A circle (center `p`, radius `rp`) against polygon, capsule or segment `q`. `p_is_b` says the
// circle is shape B, so the normal must point from the polygon to the circle; otherwise from the
// circle to the polygon.
collide_point_poly :: (p: Vec2, rp: float, q: *Poly2D, speculative: float, p_is_b: bool) -> Manifold2D {
    out: Manifold2D;

    best := 0;
    best_s := -FLOAT_MAX;

    for i: 0..q.count - 1 {
        s := dot(q.n[i], p - q.v[i]);
        if s > best_s {
            best_s = s;
            best = i;
        }
    }

    // Closest point `c` on the polygon's core and the normal from it towards `p`.
    n: Vec2;
    c: Vec2;
    dist: float;

    if q.count >= 3 && best_s <= 0 {
        n = q.n[best];
        c = p - n * best_s;
        dist = best_s;
    } else {
        j := ifx best + 1 < q.count then best + 1 else 0;
        e := q.v[j] - q.v[best];
        ee := dot(e, e);
        t := ifx ee > 0 then clamp(dot(p - q.v[best], e) / ee, 0, 1) else 0;

        c = q.v[best] + e * t;
        d := p - c;
        u, len := split_length(d);

        if len > 0.000001 {
            n = u;
        } else {
            n = q.n[best];
        }

        dist = len;
    }

    sep := dist - rp - q.radius;
    if sep > speculative return out;

    surface_q := c + n * q.radius;
    surface_p := p - n * rp;

    out.count = 1;
    out.points[0].point = (surface_q + surface_p) * 0.5;
    out.points[0].separation = sep;
    out.points[0].id = 0;
    out.normal = ifx p_is_b then n else -n;

    // The feature id keeps a circle on the same polygon edge matched from step to step.
    return out;
}

collide_poly_poly :: (a: *Poly2D, b: *Poly2D, speculative: float, linear_slop: float) -> Manifold2D {
    out: Manifold2D;

    edge_a, sep_a := find_max_separation(a, b);
    edge_b, sep_b := find_max_separation(b, a);

    radius := a.radius + b.radius;

    if sep_a > speculative + radius || sep_b > speculative + radius return out;

    // The reference polygon is the one whose face is furthest from the other (A wins near ties).
    flip := sep_b > sep_a + 0.1 * linear_slop;
    poly1, poly2: *Poly2D;
    edge1: s32;

    if flip {
        poly1 = b;
        poly2 = a;
        edge1 = edge_b;
    } else {
        poly1 = a;
        poly2 = b;
        edge1 = edge_a;
    }

    normal := poly1.n[edge1];

    // The incident edge is the one on the other polygon most anti-parallel to the reference normal.
    edge2: s32 = 0;
    min_dot := FLOAT_MAX;

    for i: 0..poly2.count - 1 {
        d := dot(normal, poly2.n[i]);
        if d < min_dot {
            min_dot = d;
            edge2 = xx i;
        }
    }

    i11 := edge1;
    i12: s32 = ifx edge1 + 1 < poly1.count then edge1 + 1 else 0;
    i21 := edge2;
    i22: s32 = ifx edge2 + 1 < poly2.count then edge2 + 1 else 0;

    v11 := poly1.v[i11];
    v12 := poly1.v[i12];
    v21 := poly2.v[i21];
    v22 := poly2.v[i22];

    // Separated shapes may be closest at a pair of corners, which clipping would misreport.
    if max(sep_a, sep_b) > 0.1 * linear_slop {
        sd := segment_distance(v11, v12, v21, v22);
        f1 := sd.fraction1;
        f2 := sd.fraction2;
        corner := (f1 == 0 || f1 == 1) && (f2 == 0 || f2 == 1);

        if corner {
            dist := sqrt(sd.distance_squared);
            if dist > speculative + radius return out;

            n: Vec2;

            if dist > 0.000001 {
                n = (sd.closest2 - sd.closest1) * (1 / dist);
            } else {
                n = normal;
            }

            ca := sd.closest1 + n * poly1.radius;
            cb := sd.closest2 - n * poly2.radius;
            id1: s32 = ifx f1 == 0 then i11 else i12;
            id2: s32 = ifx f2 == 0 then i21 else i22;

            out.count = 1;
            out.points[0].separation = dist - radius;
            out.points[0].point = (ca + cb) * 0.5;

            if flip {
                out.normal = -n;
                out.points[0].id = make_feature_id(id2, id1);
            } else {
                out.normal = n;
                out.points[0].id = make_feature_id(id1, id2);
            }

            return out;
        }
    }

    // Clip the incident edge to the reference edge's side planes.
    tangent := perp_left(normal);
    lower1: float = 0;
    upper1 := dot(v12 - v11, tangent);

    // The incident edge runs against the tangent because of the winding order.
    upper2 := dot(v21 - v11, tangent);
    lower2 := dot(v22 - v11, tangent);

    v_lower: Vec2;

    if lower2 < lower1 && upper2 - lower2 > 0.00000012 {
        v_lower = mix(v22, v21, (lower1 - lower2) / (upper2 - lower2));
    } else {
        v_lower = v22;
    }

    v_upper: Vec2;

    if upper2 > upper1 && upper2 - lower2 > 0.00000012 {
        v_upper = mix(v22, v21, (upper1 - lower2) / (upper2 - lower2));
    } else {
        v_upper = v21;
    }

    sep_lower := dot(v_lower - v11, normal);
    sep_upper := dot(v_upper - v11, normal);

    // Put the points halfway between the two surfaces.
    r1 := poly1.radius;
    r2 := poly2.radius;

    v_lower = v_lower + normal * (0.5 * (r1 - r2 - sep_lower));
    v_upper = v_upper + normal * (0.5 * (r1 - r2 - sep_upper));

    if !flip {
        out.normal = normal;
        add_clip_point(*out, v_lower, sep_lower - radius, make_feature_id(i11, i22), speculative);
        add_clip_point(*out, v_upper, sep_upper - radius, make_feature_id(i12, i21), speculative);
    } else {
        out.normal = -normal;
        add_clip_point(*out, v_upper, sep_upper - radius, make_feature_id(i21, i12), speculative);
        add_clip_point(*out, v_lower, sep_lower - radius, make_feature_id(i22, i11), speculative);
    }

    return out;
}

add_clip_point :: (m: *Manifold2D, point: Vec2, separation: float, id: u16, speculative: float) {
    if separation > speculative return;

    mp := *m.points[m.count];
    mp.point = point;
    mp.separation = separation;
    mp.id = id;
    m.count += 1;
}
