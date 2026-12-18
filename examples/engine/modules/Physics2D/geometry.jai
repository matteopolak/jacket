// Shapes and the geometry routines under them: convex hulls, mass properties, support points, the
// GJK distance query, segment distance and ray casts against one convex shape.
//
// Every collision shape is reduced to a `Poly2D`, a convex polygon with a rounding radius:
// a circle is one vertex with a radius, a capsule or segment two, a box or polygon three or more.
// That lets the narrowphase, the distance query, ray casts and shape casts handle every pairing
// with one set of code.

#scope_export

// The most vertices a convex polygon shape may have.
MAX_POLY_VERTICES :: 8;

// What kind of geometry a shape is.
Shape_Kind2D :: enum u8 {
    CIRCLE;
    POLYGON;
    CAPSULE;
    CHAIN;
}

// A collision shape in the local frame of its body. Build one with [circle_shape], [box_shape],
// [polygon_shape], [capsule_shape], [segment_shape] or [chain_shape], then hand it to [add_body].
//
// ```jai
// box := box_shape(0.5, 0.25);
// assert(box.kind == .POLYGON && box.count == 4);
// ```
Shape2D :: struct {
    kind: Shape_Kind2D;

    // Circle and capsule radius; zero for polygons and chains.
    radius: float;

    // Vertices used in `points`.
    count: s32;

    // Polygon vertices in counter-clockwise order, or the two capsule end points.
    points: [MAX_POLY_VERTICES] Vec2;

    // Chain points, copied by [add_body]. A chain is a run of segments for terrain. A single
    // segment keeps its two points in `points` instead.
    chain_points: [] Vec2;

    // The last chain point joins the first.
    loop: bool;

    // Only the left side of each segment (looking from a point to the next) collides.
    one_sided: bool;
}

// A convex polygon with a rounding radius, in some frame. The unit of all collision routines.
Poly2D :: struct {
    v: [MAX_POLY_VERTICES] Vec2;

    // Outward normal of the edge from `v[i]` to `v[i + 1]`. Two-vertex shapes have both sides.
    n: [MAX_POLY_VERTICES] Vec2;
    count: s32;
    radius: float;
}

// A circle of the given radius centered on the body's origin.
//
// ```jai
// c := circle_shape(0.5);
// assert(c.kind == .CIRCLE && c.radius == 0.5);
// ```
circle_shape :: (radius: float) -> Shape2D {
    shape: Shape2D;
    shape.kind = .CIRCLE;
    shape.radius = radius;
    shape.count = 1;

    return shape;
}

// A box with the given half extents centered on the body's origin.
//
// ```jai
// b := box_shape(1, 0.5);
// assert(b.points[2] == Vec2.{ 1, 0.5 });
// ```
box_shape :: (half_width: float, half_height: float) -> Shape2D {
    shape: Shape2D;
    shape.kind = .POLYGON;
    shape.count = 4;
    shape.points[0] = .{ -half_width, -half_height };
    shape.points[1] = .{ half_width, -half_height };
    shape.points[2] = .{ half_width, half_height };
    shape.points[3] = .{ -half_width, half_height };

    return shape;
}

// A box with the given half extents, rotated by `angle` and moved by `center` in the body's frame.
//
// ```jai
// b := offset_box_shape(1, 1, Vec2.{ 5, 0 }, 0);
// assert(b.points[0] == Vec2.{ 4, -1 });
// ```
offset_box_shape :: (half_width: float, half_height: float, center: Vec2, angle: float) -> Shape2D {
    shape := box_shape(half_width, half_height);
    q := rot2(angle);
    for 0..3 shape.points[it] = rot_apply(q, shape.points[it]) + center;

    return shape;
}

// The convex hull of `points` as a polygon shape. Points closer than a millimetre are merged and
// hulls with more than [MAX_POLY_VERTICES] corners lose the least important ones. A hull with fewer
// than three corners gives a shape with `count == 0`, which [add_body] refuses.
//
// ```jai
// pts := Vec2.[Vec2.{ 0, 0 }, Vec2.{ 2, 0 }, Vec2.{ 1, 1 }, Vec2.{ 2, 2 }, Vec2.{ 0, 2 }];
// s := polygon_shape(pts);
// assert(s.count == 4);
// ```
polygon_shape :: (points: [] Vec2) -> Shape2D {
    shape: Shape2D;
    shape.kind = .POLYGON;
    shape.count = compute_hull(points, *shape.points);

    return shape;
}

// A capsule: the segment from `a` to `b` swept by a circle of the given radius.
//
// ```jai
// c := capsule_shape(Vec2.{ 0, -1 }, Vec2.{ 0, 1 }, 0.5);
// assert(c.kind == .CAPSULE && c.count == 2);
// ```
capsule_shape :: (a: Vec2, b: Vec2, radius: float) -> Shape2D {
    shape: Shape2D;
    shape.kind = .CAPSULE;
    shape.radius = radius;
    shape.count = 2;
    shape.points[0] = a;
    shape.points[1] = b;

    return shape;
}

// A single two-sided line segment, for walls and thin barriers. Segments have no mass, so use them
// on static or kinematic bodies.
segment_shape :: (a: Vec2, b: Vec2) -> Shape2D {
    shape: Shape2D;
    shape.kind = .CHAIN;
    shape.count = 2;
    shape.points[0] = a;
    shape.points[1] = b;

    return shape;
}

// A chain of segments through `points`, for terrain. With `loop` the last point joins the first.
// With `one_sided` only the left side of each segment collides (looking from one point to the next),
// so terrain listed from left to right collides from above. [add_body] copies the points. Chains
// have no mass, so use them on static or kinematic bodies.
//
// ```jai
// pts := Vec2.[Vec2.{ -5, 0 }, Vec2.{ 0, 1 }, Vec2.{ 5, 0 }];
// ground := chain_shape(pts, false, true);
// assert(ground.chain_points.count == 3 && ground.one_sided);
// ```
chain_shape :: (points: [] Vec2, loop := false, one_sided := false) -> Shape2D {
    shape: Shape2D;
    shape.kind = .CHAIN;
    shape.chain_points = points;
    shape.loop = loop;
    shape.one_sided = one_sided;

    return shape;
}

#scope_module

// The shape as a `Poly2D` (a chain gives its first segment).
poly_of :: (shape: *Shape2D) -> Poly2D {
    poly: Poly2D;
    poly.radius = shape.radius;
    poly.count = shape.count;
    memcpy(poly.v.data, shape.points.data, shape.count * size_of(Vec2));

    finish_poly(*poly);

    return poly;
}

// Fills in the edge normals of a polygon whose vertices and count are set.
finish_poly :: (poly: *Poly2D) {
    n := poly.count;
    if n == 2 {
        e := split_length(poly.v[1] - poly.v[0]);
        poly.n[0] = perp_right(e);
        poly.n[1] = -poly.n[0];
    } else if n >= 3 {
        for i: 0..n - 1 {
            j := ifx i + 1 < n then i + 1 else 0;
            e := split_length(poly.v[j] - poly.v[i]);
            poly.n[i] = perp_right(e);
        }
    }
}

// `poly` moved by `xf`.
poly_transform :: (poly: Poly2D, xf: Xf2D) -> Poly2D {
    out := poly;

    for 0..poly.count - 1 {
        out.v[it] = xf_apply(xf, poly.v[it]);
        out.n[it] = rot_apply(xf.q, poly.n[it]);
    }

    return out;
}

// The box around `poly` after it is moved by `xf`.
poly_aabb :: (poly: *Poly2D, xf: Xf2D) -> Aabb2 {
    p := xf_apply(xf, poly.v[0]);
    box := Aabb2.{ p, p };

    for 1..poly.count - 1 box = merge(box, xf_apply(xf, poly.v[it]));

    return inflate(box, poly.radius);
}

// The index of the vertex furthest along `d`; the first one wins a tie.
poly_support :: (poly: *Poly2D, d: Vec2) -> s32 {
    best: s32 = 0;
    best_value := dot(poly.v[0], d);

    for i: 1..poly.count - 1 {
        value := dot(poly.v[i], d);
        if value > best_value {
            best = xx i;
            best_value = value;
        }
    }

    return best;
}

// The vertices of `points` that form the convex hull, counter-clockwise, written to `out`. Returns
// the corner count, or 0 when the points do not span an area.
compute_hull :: (points: [] Vec2, out: *[MAX_POLY_VERTICES] Vec2) -> s32 {
    WELD :: 0.001;

    // Weld near-duplicates, keeping the first of each cluster.
    pts: [..] Vec2;
    pts.allocator = temp;

    for p: points {
        dup := false;

        for q: pts {
            if length_squared(p - q) < WELD * WELD {
                dup = true;
                break;
            }
        }

        if !dup array_add(*pts, p);
    }

    if pts.count < 3 return 0;

    // Insertion sort by x, then y.
    for i: 1..pts.count - 1 {
        key := pts[i];
        j := i - 1;

        while j >= 0 && (pts[j].x > key.x || (pts[j].x == key.x && pts[j].y > key.y)) {
            pts[j + 1] = pts[j];
            j -= 1;
        }

        pts[j + 1] = key;
    }

    // Andrew's monotone chain.
    hull: [..] Vec2;
    hull.allocator = temp;

    for p: pts {
        while hull.count >= 2 && det2(hull[hull.count - 1] - hull[hull.count - 2], p - hull[hull.count - 2]) <= 0 {
            hull.count -= 1;
        }

        array_add(*hull, p);
    }

    lower := hull.count + 1;

    for i: 0..pts.count - 2 {
        p := pts[pts.count - 2 - i];
        while hull.count >= lower && det2(hull[hull.count - 1] - hull[hull.count - 2], p - hull[hull.count - 2]) <= 0 {
            hull.count -= 1;
        }

        array_add(*hull, p);
    }

    hull.count -= 1;
    if hull.count < 3 return 0;

    // Drop the least important corners until the hull fits.
    while hull.count > MAX_POLY_VERTICES {
        best := 0;
        best_area := FLOAT_MAX;

        for i: 0..hull.count - 1 {
            a := hull[(i + hull.count - 1) % hull.count];
            b := hull[i];
            c := hull[(i + 1) % hull.count];
            area := abs(det2(b - a, c - a));

            if area < best_area {
                best_area = area;
                best = i;
            }
        }

        for j: best..hull.count - 2 hull[j] = hull[j + 1];

        hull.count -= 1;
    }

    for 0..hull.count - 1 out.*[it] = hull[it];

    return cast(s32) hull.count;
}

// Mass, center of mass and rotational inertia of a shape.
Mass_Data2D :: struct {
    mass: float;
    center: Vec2;

    // About the center of mass.
    inertia: float;
}

// Mass properties of `shape` at the given density.
compute_mass :: (shape: *Shape2D, density: float) -> Mass_Data2D {
    data: Mass_Data2D;

    if shape.kind == {
        case .CIRCLE;
            r := shape.radius;

            data.mass = density * cast(float) PI * r * r;
            data.inertia = 0.5 * data.mass * r * r;
        case .POLYGON;
            // Measure from the average of the corners: the fan of triangles is then symmetric for
            // symmetric shapes, which keeps a box's computed center exactly zero.
            origin: Vec2;
            for 0..shape.count - 1 origin = origin + shape.points[it];

            origin = origin * (1.0 / cast(float) shape.count);
            center: Vec2;
            area: float;
            rot_inertia: float;

            for i: 0..shape.count - 1 {
                e1 := shape.points[i] - origin;
                e2 := shape.points[(i + 1) % shape.count] - origin;
                d := det2(e1, e2);
                tri_area := 0.5 * d;

                area += tri_area;
                center = center + (e1 + e2) * (tri_area * (1.0 / 3.0));
                intx2 := e1.x * e1.x + e2.x * e1.x + e2.x * e2.x;
                inty2 := e1.y * e1.y + e2.y * e1.y + e2.y * e2.y;

                rot_inertia += (0.25 * (1.0 / 3.0) * d) * (intx2 + inty2);
            }

            if area > 0 {
                center = center * (1 / area);
                data.center = origin + center;
                data.mass = density * area;
                data.inertia = density * rot_inertia - data.mass * dot(center, center);
            }
        case .CAPSULE;
            r := shape.radius;
            len := length(shape.points[1] - shape.points[0]);
            circle_mass := density * cast(float) PI * r * r;
            box_mass := density * (2 * r * len);

            data.mass = circle_mass + box_mass;
            data.center = (shape.points[0] + shape.points[1]) * 0.5;
            lc := 4 * r / (3 * cast(float) PI);
            h := 0.5 * len;
            circle_inertia := circle_mass * (0.5 * r * r + h * h + 2 * h * lc);
            box_inertia := box_mass * (4 * r * r + len * len) / 12;

            data.inertia = circle_inertia + box_inertia;
        case .CHAIN;
    }

    return data;
}

// What [gjk_distance] found: closest points on the two cores and the distance between them.
Gjk_Result2D :: struct {
    point_a: Vec2;
    point_b: Vec2;

    // Distance between the core polygons (their radii are not subtracted); zero when they overlap.
    distance: float;
    iterations: s32;
}

Simplex_Vertex :: struct {
    wa: Vec2;
    wb: Vec2;
    w: Vec2;
    a: float;
    index_a: s32;
    index_b: s32;
}

Simplex :: struct {
    v: [3] Simplex_Vertex;
    count: s32;
}

// Distance between the cores of two convex polygons, each given with its transform. A general
// GJK query: it works for any pair of shapes, which the narrowphase uses when SAT is not enough
// and shape casts use at every step.
gjk_distance :: (pa: *Poly2D, xa: Xf2D, pb: *Poly2D, xb: Xf2D) -> Gjk_Result2D {
    // Work in A's frame: B's vertices are moved into it once.
    rel := xf_relative(xa, xb);
    vb: [MAX_POLY_VERTICES] Vec2;

    for 0..pb.count - 1 vb[it] = xf_apply(rel, pb.v[it]);

    pb_local := pb.*;

    memcpy(pb_local.v.data, vb.data, pb.count * size_of(Vec2));

    simplex: Simplex;
    simplex.count = 1;
    simplex.v[0].index_a = 0;
    simplex.v[0].index_b = 0;
    simplex.v[0].wa = pa.v[0];
    simplex.v[0].wb = vb[0];
    simplex.v[0].w = vb[0] - pa.v[0];
    simplex.v[0].a = 1;

    iterations: s32 = 0;
    while iterations < 20 {
        saved_a: [3] s32;
        saved_b: [3] s32;
        save_count := simplex.count;

        for 0..save_count - 1 {
            saved_a[it] = simplex.v[it].index_a;
            saved_b[it] = simplex.v[it].index_b;
        }

        if simplex.count == 2 solve_simplex2(*simplex);
        else if simplex.count == 3 solve_simplex3(*simplex);

        if simplex.count == 3 break;

        d := simplex_search_direction(*simplex);
        if dot(d, d) < 0.000000000001 break;

        vtx := *simplex.v[simplex.count];
        vtx.index_a = poly_support(pa, -d);
        vtx.wa = pa.v[vtx.index_a];
        vtx.index_b = poly_support(*pb_local, d);
        vtx.wb = vb[vtx.index_b];
        vtx.w = vtx.wb - vtx.wa;

        iterations += 1;

        duplicate := false;

        for 0..save_count - 1 {
            if vtx.index_a == saved_a[it] && vtx.index_b == saved_b[it] {
                duplicate = true;
                break;
            }
        }

        if duplicate break;

        simplex.count += 1;
    }

    result: Gjk_Result2D;
    result.iterations = iterations;

    if simplex.count == 1 {
        result.point_a = simplex.v[0].wa;
        result.point_b = simplex.v[0].wb;
    } else if simplex.count == 2 {
        result.point_a = simplex.v[0].wa * simplex.v[0].a + simplex.v[1].wa * simplex.v[1].a;
        result.point_b = simplex.v[0].wb * simplex.v[0].a + simplex.v[1].wb * simplex.v[1].a;
    } else {
        result.point_a = simplex.v[0].wa * simplex.v[0].a + simplex.v[1].wa * simplex.v[1].a
            + simplex.v[2].wa * simplex.v[2].a;
        result.point_b = result.point_a;
    }

    result.distance = length(result.point_b - result.point_a);
    result.point_a = xf_apply(xa, result.point_a);
    result.point_b = xf_apply(xa, result.point_b);

    return result;
}

simplex_search_direction :: (s: *Simplex) -> Vec2 {
    if s.count == 1 return -s.v[0].w;

    e12 := s.v[1].w - s.v[0].w;
    sgn := det2(e12, -s.v[0].w);

    if sgn > 0 return perp_left(e12);

    return perp_right(e12);
}

solve_simplex2 :: (s: *Simplex) {
    w1 := s.v[0].w;
    w2 := s.v[1].w;
    e12 := w2 - w1;

    d12_2 := -dot(w1, e12);

    if d12_2 <= 0 {
        s.v[0].a = 1;
        s.count = 1;
        return;
    }

    d12_1 := dot(w2, e12);
    if d12_1 <= 0 {
        s.v[1].a = 1;
        s.count = 1;
        s.v[0] = s.v[1];
        return;
    }

    inv := 1 / (d12_1 + d12_2);

    s.v[0].a = d12_1 * inv;
    s.v[1].a = d12_2 * inv;
    s.count = 2;
}

solve_simplex3 :: (s: *Simplex) {
    w1 := s.v[0].w;
    w2 := s.v[1].w;
    w3 := s.v[2].w;

    e12 := w2 - w1;
    d12_1 := dot(w2, e12);
    d12_2 := -dot(w1, e12);

    e13 := w3 - w1;
    d13_1 := dot(w3, e13);
    d13_2 := -dot(w1, e13);

    e23 := w3 - w2;
    d23_1 := dot(w3, e23);
    d23_2 := -dot(w2, e23);

    n123 := det2(e12, e13);
    d123_1 := n123 * det2(w2, w3);
    d123_2 := n123 * det2(w3, w1);
    d123_3 := n123 * det2(w1, w2);

    if d12_2 <= 0 && d13_2 <= 0 {
        s.v[0].a = 1;
        s.count = 1;
        return;
    }

    if d12_1 > 0 && d12_2 > 0 && d123_3 <= 0 {
        inv := 1 / (d12_1 + d12_2);

        s.v[0].a = d12_1 * inv;
        s.v[1].a = d12_2 * inv;
        s.count = 2;

        return;
    }

    if d13_1 > 0 && d13_2 > 0 && d123_2 <= 0 {
        inv := 1 / (d13_1 + d13_2);

        s.v[0].a = d13_1 * inv;
        s.v[2].a = d13_2 * inv;
        s.count = 2;
        s.v[1] = s.v[2];

        return;
    }

    if d12_1 <= 0 && d23_2 <= 0 {
        s.v[1].a = 1;
        s.count = 1;
        s.v[0] = s.v[1];
        return;
    }

    if d13_1 <= 0 && d23_1 <= 0 {
        s.v[2].a = 1;
        s.count = 1;
        s.v[0] = s.v[2];
        return;
    }

    if d23_1 > 0 && d23_2 > 0 && d123_1 <= 0 {
        inv := 1 / (d23_1 + d23_2);

        s.v[1].a = d23_1 * inv;
        s.v[2].a = d23_2 * inv;
        s.count = 2;
        s.v[0] = s.v[2];

        return;
    }

    inv := 1 / (d123_1 + d123_2 + d123_3);

    s.v[0].a = d123_1 * inv;
    s.v[1].a = d123_2 * inv;
    s.v[2].a = d123_3 * inv;
    s.count = 3;
}

// The closest points between segments `p1`-`q1` and `p2`-`q2`, their parameters along each, and
// the squared distance.
Segment_Distance2D :: struct {
    closest1: Vec2;
    closest2: Vec2;
    fraction1: float;
    fraction2: float;
    distance_squared: float;
}

segment_distance :: (p1: Vec2, q1: Vec2, p2: Vec2, q2: Vec2) -> Segment_Distance2D {
    out: Segment_Distance2D;
    d1 := q1 - p1;
    d2 := q2 - p2;
    r := p1 - p2;
    dd1 := dot(d1, d1);
    dd2 := dot(d2, d2);
    rd1 := dot(r, d1);
    rd2 := dot(r, d2);

    EPS_SQR :: 0.00000000000001;

    f1: float;
    f2: float;

    if dd1 < EPS_SQR || dd2 < EPS_SQR {
        if dd1 >= EPS_SQR {
            f1 = clamp(-rd1 / dd1, 0, 1);
        } else if dd2 >= EPS_SQR {
            f2 = clamp(rd2 / dd2, 0, 1);
        }
    } else {
        d12 := dot(d1, d2);
        denom := dd1 * dd2 - d12 * d12;

        if denom != 0 f1 = clamp((d12 * rd2 - rd1 * dd2) / denom, 0, 1);

        f2 = (d12 * f1 + rd2) / dd2;
        if f2 < 0 {
            f2 = 0;
            f1 = clamp(-rd1 / dd1, 0, 1);
        } else if f2 > 1 {
            f2 = 1;
            f1 = clamp((d12 - rd1) / dd1, 0, 1);
        }
    }

    out.closest1 = p1 + d1 * f1;
    out.closest2 = p2 + d2 * f2;
    out.fraction1 = f1;
    out.fraction2 = f2;
    out.distance_squared = length_squared(out.closest1 - out.closest2);

    return out;
}

// A ray cast against one polygon in its own frame.
Poly_Ray_Hit :: struct {
    hit: bool;
    fraction: float;
    normal: Vec2;
}

// Casts the segment from `origin` along `translation` (fraction 0 to `max_fraction`) against
// `poly`. A start inside the shape hits at fraction 0 with the normal opposite the ray.
ray_cast_poly :: (poly: *Poly2D, origin: Vec2, translation: Vec2, max_fraction: float) -> Poly_Ray_Hit {
    out: Poly_Ray_Hit;

    if poly.radius > 0 {
        if poly.count == 1 return ray_cast_circle(poly.v[0], poly.radius, origin, translation, max_fraction);

        // Capsule: the rectangle between the offset edges and the two end caps.
        best: Poly_Ray_Hit;
        e, len := split_length(poly.v[1] - poly.v[0]);
        side := perp_left(e) * poly.radius;
        rect: Poly2D;
        rect.count = 4;
        rect.v[0] = poly.v[0] - side;
        rect.v[1] = poly.v[1] - side;
        rect.v[2] = poly.v[1] + side;
        rect.v[3] = poly.v[0] + side;
        finish_poly(*rect);
        if len > 0 best = ray_cast_poly(*rect, origin, translation, max_fraction);

        for 0..1 {
            h := ray_cast_circle(poly.v[it], poly.radius, origin, translation, max_fraction);
            if h.hit && (!best.hit || h.fraction < best.fraction) best = h;
        }

        return best;
    }

    if poly.count == 2 return ray_cast_segment(poly.v[0], poly.v[1], origin, translation, max_fraction);
    if poly.count < 3 return out;

    lower: float = 0;
    upper := max_fraction;
    index := -1;

    for i: 0..poly.count - 1 {
        numerator := dot(poly.n[i], poly.v[i] - origin);
        denominator := dot(poly.n[i], translation);

        if denominator == 0 {
            if numerator < 0 return out;
        } else if denominator < 0 && numerator < lower * denominator {
            lower = numerator / denominator;
            index = i;
        } else if denominator > 0 && numerator < upper * denominator {
            upper = numerator / denominator;
        }

        if upper < lower return out;
    }

    out.hit = true;

    if index >= 0 {
        out.fraction = lower;
        out.normal = poly.n[index];
    } else {
        out.fraction = 0;
        out.normal = -unit2(translation);
    }

    return out;
}

// Ray against a circle; a start inside hits at fraction 0.
ray_cast_circle :: (
    center: Vec2,
    radius: float,
    origin: Vec2,
    translation: Vec2,
    max_fraction: float
) -> Poly_Ray_Hit {
    out: Poly_Ray_Hit;
    s := origin - center;
    c := dot(s, s) - radius * radius;

    if c <= 0 {
        out.hit = true;
        out.normal = -unit2(translation);
        return out;
    }

    a := dot(translation, translation);
    if a <= 0 return out;

    b := dot(s, translation);
    disc := b * b - a * c;

    if disc < 0 return out;

    t := (-b - sqrt(disc)) / a;
    if t < 0 || t > max_fraction return out;

    out.hit = true;
    out.fraction = t;
    out.normal = unit2(s + translation * t);

    return out;
}

// Ray against a two-sided segment; the normal faces the ray.
ray_cast_segment :: (
    a: Vec2,
    b: Vec2,
    origin: Vec2,
    translation: Vec2,
    max_fraction: float
) -> Poly_Ray_Hit {
    out: Poly_Ray_Hit;
    e := b - a;
    ee := dot(e, e);

    if ee <= 0 return out;

    n := perp_right(e);
    nlen := sqrt(ee);

    n = n * (1 / nlen);
    denominator := dot(n, translation);
    if denominator == 0 return out;

    t := dot(n, a - origin) / denominator;
    if t < 0 || t > max_fraction return out;

    p := origin + translation * t;
    u := dot(p - a, e) / ee;

    if u < 0 || u > 1 return out;

    out.hit = true;
    out.fraction = t;
    out.normal = ifx denominator < 0 then n else -n;

    return out;
}
