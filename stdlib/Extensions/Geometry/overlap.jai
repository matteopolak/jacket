// Overlap tests between shapes, and classifying shapes against planes and view volumes.

// ---- Overlap ----

// Whether two shapes share a point. Shapes are closed, so touching counts as overlapping, and
// solid, so a shape inside another overlaps it. It takes any pair, in either order, of
//
// | | [Sphere] | [Aabb] | [Obb] | [Capsule] | [Segment] | [Triangle] | [Plane] |
// | --- | --- | --- | --- | --- | --- | --- | --- |
// | [Sphere] | yes | yes | yes | yes | yes | yes | yes |
// | [Aabb] | | yes | yes | yes | yes | yes | yes |
// | [Obb] | | | yes | yes | yes | yes | yes |
// | [Capsule] | | | | yes | yes | yes | yes |
// | [Segment] | | | | | yes | yes | yes |
// | [Triangle] | | | | | | yes | yes |
//
// and a [Frustum] with any of them but a plane (conservative, see [classify]). A [Plane]
// is an infinite surface, so a shape overlaps it when it reaches both sides or touches it. Shapes
// must have one dimension and one float type. Rays are not here: [raycast] answers whether a ray
// hits.
//
// Edge cases:
//
// - An empty `Aabb` overlaps nothing.
// - A [Triangle] is a flat region; two triangles in one plane overlap where they share area.
// - A [Triangle] whose corners are on one line is the segment or point they span, and meets as one.
// - Two [Segment]s in 3D, or a segment and a box, triangle or plane, overlap only when they meet
//   exactly, which rounding rarely allows. Use `overlaps(a, b, tolerance)`, which takes a distance.
// - A shape with a negative radius or half size overlaps nothing.
//
// ```jai
// #import "Extensions/Linear";
// a := Sphere3.{ center = Vec3.ZERO, radius = 1 };
// b := Aabb3.{ min = Vec3.{ 1, -1, -1 }, max = Vec3.{ 3, 1, 1 } };
// assert(overlaps(a, b) && overlaps(b, a));
// assert(!overlaps(a, Aabb3.{ min = Vec3.{ 1.5, 1.5, 0 }, max = Vec3.{ 3, 3, 1 } }));
// ```
overlaps :: (a: $A, b: $B) -> bool #modify {
    return overlap_pair_valid(A, B);
} {
    if is_void(a) || is_void(b) return false;

    #if kind_rank(A) > kind_rank(B) {
        return overlaps(b, a);
    } else #if shape_kind(A) == .SPHERE {
        return sphere_overlaps(a, b);
    } else #if shape_kind(A) == .AABB {
        return box_overlaps(a, b);
    } else #if shape_kind(A) == .OBB {
        return box_overlaps(a, b);
    } else #if shape_kind(A) == .CAPSULE || shape_kind(A) == .SEGMENT {
        return rounded_overlaps(a, b);
    } else {
        return triangle_overlaps(a, b);
    }
}

// Whether two shapes are within `tolerance` of each other: they overlap, or the gap between them is at
// most `tolerance`. It takes the pairs [overlaps] takes, except those with a [Frustum]. Use it where
// rounding decides an exact test: two 3D segments that should meet, a segment resting on a
// triangle or box, a segment touching a plane. A `tolerance` of 0 is [overlaps], and a negative one
// matches nothing.
//
// ```jai
// #import "Extensions/Linear";
// a := Segment3.{ a = Vec3.{ -1, 0, 0 }, b = Vec3.{ 1, 0, 0 } };
// b := Segment3.{ a = Vec3.{ 0, 1.0e-6, -1 }, b = Vec3.{ 0, 1.0e-6, 1 } };
// assert(!overlaps(a, b) && overlaps(a, b, 1.0e-5));
// assert(!overlaps(a, b, 1.0e-7));
// ```
overlaps :: (a: $A, b: $B, tolerance: A.T) -> bool #modify {
    if shape_kind(A) == .FRUSTUM || shape_kind(B) == .FRUSTUM {
        return false, "Geometry: overlaps with a tolerance does not take a frustum; use classify";
    }

    return overlap_pair_valid(A, B);
} {
    if tolerance < 0 return false;

    #if kind_rank(A) > kind_rank(B) {
        return overlaps(b, a, tolerance);
    } else #if shape_kind(A) == .SPHERE {
        if a.radius < 0 return false;
        return overlaps(Sphere(A.N, A.T).{ a.center, a.radius + tolerance }, b);
    } else #if shape_kind(A) == .CAPSULE || shape_kind(A) == .SEGMENT {
        radius := rounded_radius(a);
        if radius < 0 return false;
        return overlaps(Capsule(A.N, A.T).{ a.a, a.b, radius + tolerance }, b);
    } else #if shape_kind(B) == .CAPSULE || shape_kind(B) == .SEGMENT {
        radius := rounded_radius(b);
        if radius < 0 return false;
        return overlaps(a, Capsule(A.N, A.T).{ b.a, b.b, radius + tolerance });
    } else #if shape_kind(B) == .PLANE {
        #if shape_kind(A) == .AABB {
            if is_empty(a) return false;
        }

        low, high := extent_on(a, b.normal);

        return low - tolerance <= b.offset && b.offset <= high + tolerance;
    } else {
        #if shape_kind(A) == .AABB {
            if is_empty(a) return false;
        }

        #if shape_kind(B) == .AABB {
            if is_empty(b) return false;
        }

        return overlaps(a, b) || polytope_distance_squared(a, b) <= tolerance * tolerance;
    }
}

// How a shape lies against a view volume: [Containment.OUTSIDE] when it is wholly outside some
// plane, [Containment.INSIDE] when it is wholly inside every plane, and
// [Containment.INTERSECTING] otherwise. `shape` is a 3D [Sphere], [Aabb], [Obb], [Capsule],
// [Segment] or [Triangle].
//
// The test is the usual per-plane one, so it is exact for `INSIDE` but conservative for
// `INTERSECTING`: a shape outside the volume but not wholly behind any one plane (near an edge or a
// corner) is reported as intersecting. Culling with it never drops a visible shape, and keeps a
// few that are not visible. An empty `Aabb` is `OUTSIDE`.
//
// ```jai
// #import "Extensions/Linear";
// f := frustum_zo(Frustum, perspective_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1, 10));
// near := Sphere3.{ center = Vec3.{ 0, 0, -5 }, radius = 0.5 };
// edge := Sphere3.{ center = Vec3.{ 5, 0, -5 }, radius = 1 };
// behind := Sphere3.{ center = Vec3.{ 0, 0, 5 }, radius = 1 };
// assert(classify(f, near) == .INSIDE && classify(f, edge) == .INTERSECTING && classify(f, behind) == .OUTSIDE);
// ```
classify :: (frustum: $F/Frustum_Of, shape: $S) -> Containment #modify {
    kind := shape_kind(S);
    if (kind != .SPHERE && kind != .AABB && kind != .OBB && kind != .CAPSULE && kind != .SEGMENT && kind != .TRIANGLE) || shape_element(S) != shape_element(F) {
        return false, tprint("Geometry: classify takes a frustum and a 3D sphere, box, oriented box, capsule, segment or triangle of the same float type, not % and %", F, S);
    }

    return shape_dimension(S) == 3, tprint("Geometry: classify takes a 3D shape, not %", S);
} {
    if is_void(shape) return .OUTSIDE;

    result := Containment.INSIDE;

    for frustum.planes {
        low, high := extent_on(shape, it.normal);
        if high < it.offset return .OUTSIDE;
        if low < it.offset result = .INTERSECTING;
    }

    return result;
}

#scope_module

overlap_pair_valid :: (A: Type, B: Type) -> bool, string {
    a := shape_kind(A);
    b := shape_kind(B);
    why := tprint("Geometry: overlaps does not take % and %; it takes two of sphere, box, oriented box, capsule, segment, triangle and plane, or a frustum with any of them but a plane (rays go through raycast)", A, B);

    if a == .NONE || b == .NONE || a == .RAY || b == .RAY return false, why;
    if a == .FRUSTUM && b == .FRUSTUM return false, why;
    if a == .PLANE && b == .PLANE return false, why;

    if a == .FRUSTUM || b == .FRUSTUM {
        other := ifx a == .FRUSTUM then b else a;
        if other == .PLANE return false, why;
        other_type := ifx a == .FRUSTUM then B else A;
        if shape_dimension(other_type) != 3 return false, why;
    }

    return shapes_agree(A, B, "overlaps");
}

// Whether shape `a` (any rank) and `b` overlap, for a sphere `a`.
sphere_overlaps :: (a: $A/Sphere, b: $B) -> bool {
    #if shape_kind(B) == .AABB {
        if is_empty(b) return false;
    }

    #if shape_kind(B) == .SPHERE {
        r := a.radius + b.radius;
        return distance_squared(a.center, b.center) <= r * r;
    } else #if shape_kind(B) == .PLANE {
        return sabs(signed_distance(b, a.center)) <= a.radius;
    } else #if shape_kind(B) == .FRUSTUM {
        return classify(b, a) != .OUTSIDE;
    } else #if shape_kind(B) == .CAPSULE {
        r := a.radius + b.radius;
        return distance_squared_to(Segment(A.N, A.T).{ b.a, b.b }, a.center) <= r * r;
    } else {
        return distance_squared_to(b, a.center) <= a.radius * a.radius;
    }
}

// Overlap for an axis-aligned or oriented box `a` and a shape `b` of equal or higher rank.
box_overlaps :: (a: $A, b: $B) -> bool {
    #if shape_kind(A) == .AABB {
        if is_empty(a) return false;
    }

    #if shape_kind(B) == .AABB {
        if is_empty(b) return false;
    }

    #if shape_kind(A) == .AABB && shape_kind(B) == .AABB {
        return all(less_eq(a.min, b.max)) && all(less_eq(b.min, a.max));
    } else #if shape_kind(B) == .TRIANGLE {
        if is_flat(b) {
            span := span_of(b);
            return segment_distance_squared(span.a, span.b, a) <= 0;
        }

        return separating_axis_overlap(convex_of(a), convex_of(b));
    } else #if shape_kind(B) == .AABB || shape_kind(B) == .OBB {
        return separating_axis_overlap(convex_of(a), convex_of(b));
    } else #if shape_kind(B) == .CAPSULE {
        r := b.radius;
        return segment_distance_squared(b.a, b.b, a) <= r * r;
    } else #if shape_kind(B) == .SEGMENT {
        return segment_distance_squared(b.a, b.b, a) <= 0;
    } else #if shape_kind(B) == .PLANE {
        low, high := extent_on(a, b.normal);
        return low <= b.offset && b.offset <= high;
    } else {
        return classify(b, a) != .OUTSIDE;
    }
}

// Overlap for a capsule or segment `a` and a shape `b` of equal or higher rank.
rounded_overlaps :: (a: $A, b: $B) -> bool {
    ra := rounded_radius(a);

    #if shape_kind(B) == .CAPSULE || shape_kind(B) == .SEGMENT {
        r := ra + rounded_radius(b);
        return segment_distance_squared(a.a, a.b, Segment(A.N, A.T).{ b.a, b.b }) <= r * r;
    } else #if shape_kind(B) == .FRUSTUM {
        return classify(b, a) != .OUTSIDE;
    } else #if shape_kind(B) == .PLANE {
        low, high := extent_on(a, b.normal);
        return low <= b.offset && b.offset <= high;
    } else {
        return segment_distance_squared(a.a, a.b, b) <= ra * ra;
    }
}

// Overlap for a triangle `a` and a triangle or plane `b`.
triangle_overlaps :: (a: $A, b: $B) -> bool {
    #if shape_kind(B) == .FRUSTUM {
        return classify(b, a) != .OUTSIDE;
    } else #if shape_kind(B) == .PLANE {
        low, high := extent_on(a, b.normal);
        return low <= b.offset && b.offset <= high;
    } else {
        // The separating axes come from the edges and the face, which a line or a point lacks.
        if is_flat(a) {
            span := span_of(a);

            if is_flat(b) return segment_distance_squared(span.a, span.b, span_of(b)) <= 0;
            return segment_distance_squared(span.a, span.b, b) <= 0;
        }

        if is_flat(b) {
            span := span_of(b);
            return segment_distance_squared(span.a, span.b, a) <= 0;
        }

        return separating_axis_overlap(convex_of(a), convex_of(b));
    }
}

// Whether the triangle's corners are on one line, up to the rounding of its edges.
is_flat :: (triangle: $S) -> bool {
    u := triangle.b - triangle.a;
    w := triangle.c - triangle.a;
    u_largest := max_element(abs(u));
    w_largest := max_element(abs(w));

    if u_largest == 0 || w_largest == 0 return true;

    // Scaled first, so that no product below overflows or vanishes.
    u /= u_largest;
    w /= w_largest;

    #if S.N == 2 {
        area := perp_dot(u, w);
        area_squared := area * area;
    } else {
        area_squared := length_squared(cross(u, w));
    }

    #if S.T == float32 epsilon := EPSILON;
    else epsilon := DEPSILON;

    // The square of the sine of the angle between the edges, against that of a few roundings.
    return area_squared <= 64 * epsilon * epsilon * length_squared(u) * length_squared(w);
}

// The longest side of a triangle: the segment a flat one covers.
span_of :: (triangle: $S) -> Segment(S.N, S.T) {
    ab := distance_squared(triangle.a, triangle.b);
    bc := distance_squared(triangle.b, triangle.c);
    ca := distance_squared(triangle.c, triangle.a);

    if ab >= bc && ab >= ca return .{ triangle.a, triangle.b };
    if bc >= ca return .{ triangle.b, triangle.c };

    return .{ triangle.c, triangle.a };
}

// Whether the shape holds no point: an empty box, or a negative radius or half size. Nothing
// overlaps it.
is_void :: (shape: $S) -> bool {
    #if shape_kind(S) == .SPHERE || shape_kind(S) == .CAPSULE {
        return shape.radius < 0;
    } else #if shape_kind(S) == .AABB {
        return is_empty(shape);
    } else #if shape_kind(S) == .OBB {
        for i: 0..S.N - 1 if shape.half_extents.e[i] < 0 return true;
        return false;
    } else {
        return false;
    }
}

rounded_radius :: inline (shape: $S) -> S.T {
    #if shape_kind(S) == .CAPSULE return shape.radius;
    else return 0;
}

// The range of `dot(axis, p)` over the points `p` of the shape. `axis` need not be a unit vector.
extent_on :: (shape: $S, axis: $V/Vec) -> V.T, V.T {
    #if shape_kind(S) == .SPHERE {
        c := dot(shape.center, axis);
        r := shape.radius * length(axis);
        return c - r, c + r;
    } else #if shape_kind(S) == .AABB {
        c := dot(center(shape), axis);
        r: V.T = 0;
        h := half_extents(shape);

        for i: 0..V.N - 1 r += h.e[i] * sabs(axis.e[i]);

        return c - r, c + r;
    } else #if shape_kind(S) == .OBB {
        c := dot(shape.center, axis);
        r: V.T = 0;
        for j: 0..V.N - 1 r += shape.half_extents.e[j] * sabs(dot(shape.axes.cols[j], axis));
        return c - r, c + r;
    } else #if shape_kind(S) == .CAPSULE {
        da := dot(shape.a, axis);
        db := dot(shape.b, axis);
        r := shape.radius * length(axis);
        return smin(da, db) - r, smax(da, db) + r;
    } else #if shape_kind(S) == .SEGMENT {
        da := dot(shape.a, axis);
        db := dot(shape.b, axis);
        return smin(da, db), smax(da, db);
    } else {
        da := dot(shape.a, axis);
        db := dot(shape.b, axis);
        dc := dot(shape.c, axis);
        return smin(da, smin(db, dc)), smax(da, smax(db, dc));
    }
}

// ---- Separating axis test ----

// A convex polytope for the separating axis test: its corners, the directions of its edges (3D
// only) and the candidate axes of its faces. A flat shape (a triangle in 3D) also has the in-plane
// perpendiculars of its edges, which separate coplanar shapes.
Convex :: struct(N: int, T: Type) {
    verts: [8] Vec(N, T);
    vert_count: int;
    edges: [3] Vec(N, T);
    edge_count: int;
    normals: [4] Vec(N, T);
    normal_count: int;
}

convex_of :: (box: $A) -> Convex(A.N, A.T) {
    #if shape_kind(A) == .TRIANGLE {
        result: Convex(A.N, A.T);
        result.verts[0] = box.a;
        result.verts[1] = box.b;
        result.verts[2] = box.c;
        result.vert_count = 3;

        #if A.N == 2 {
            result.normals[0] = perp(box.b - box.a);
            result.normals[1] = perp(box.c - box.b);
            result.normals[2] = perp(box.a - box.c);
            result.normal_count = 3;
        } else {
            n := cross(box.b - box.a, box.c - box.a);

            result.edges[0] = box.b - box.a;
            result.edges[1] = box.c - box.b;
            result.edges[2] = box.a - box.c;
            result.edge_count = 3;
            result.normals[0] = n;
            result.normals[1] = cross(n, result.edges[0]);
            result.normals[2] = cross(n, result.edges[1]);
            result.normals[3] = cross(n, result.edges[2]);
            result.normal_count = 4;
        }

        return result;
    } else {
        result: Convex(A.N, A.T);

        #if shape_kind(A) == .AABB {
            c := center(box);
            h := half_extents(box);
            axes := Mat(A.N, A.T).IDENTITY;
        } else {
            c := box.center;
            h := box.half_extents;
            axes := box.axes;
        }

        count := 1 << A.N;

        for k: 0..count - 1 {
            p := c;

            for j: 0..A.N - 1 {
                p += axes.cols[j] * (ifx (k >> j) & 1 then h.e[j] else -h.e[j]);
            }

            result.verts[k] = p;
        }

        result.vert_count = count;

        for j: 0..A.N - 1 {
            result.normals[j] = axes.cols[j];
            result.edges[j] = axes.cols[j];
        }

        result.normal_count = A.N;
        #if A.N == 3 result.edge_count = 3;

        return result;
    }
}

// The square of the gap between two convex polytopes (boxes and triangles) that do not overlap: the
// nearest pair of features is a corner against the other shape, or in 3D an edge against an edge.
polytope_distance_squared :: (a: $A, b: $B) -> A.T {
    ca := convex_of(a);
    cb := convex_of(b);
    best := infinity(A.T);

    for i: 0..ca.vert_count - 1 best = smin(best, distance_squared_to(b, ca.verts[i]));
    for i: 0..cb.vert_count - 1 best = smin(best, distance_squared_to(a, cb.verts[i]));

    #if A.N == 3 {
        edges_a, count_a := polytope_edges(ca);
        edges_b, count_b := polytope_edges(cb);

        for i: 0..count_a - 1 {
            for j: 0..count_b - 1 {
                p, q := closest_between_segments(edges_a[i].a, edges_a[i].b, edges_b[j].a, edges_b[j].b);
                best = smin(best, distance_squared(p, q));
            }
        }
    }

    return best;
}

// The edges of a 3D box (12, corners that differ in one bit of their index) or triangle (3).
polytope_edges :: (shape: Convex(3, $T)) -> [12] Segment(3, T), int {
    edges: [12] Segment(3, T);
    count := 0;

    if shape.vert_count == 3 {
        for i: 0..2 {
            edges[i] = .{ shape.verts[i], shape.verts[(i + 1) % 3] };
        }

        return edges, 3;
    }

    for k: 0..7 {
        for j: 0..2 {
            if ((k >> j) & 1) == 0 {
                edges[count] = .{ shape.verts[k], shape.verts[k | (1 << j)] };
                count += 1;
            }
        }
    }

    return edges, count;
}

// Whether `axis` (not necessarily a unit vector) leaves a gap between the two polytopes.
axis_separates :: (a: Convex($N, $T), b: Convex(N, T), axis: Vec(N, T)) -> bool {
    if dot(axis, axis) == 0 return false;

    low_a := infinity(T);
    high_a := -infinity(T);
    low_b := infinity(T);
    high_b := -infinity(T);

    for i: 0..a.vert_count - 1 {
        d := dot(a.verts[i], axis);
        low_a = smin(low_a, d);
        high_a = smax(high_a, d);
    }

    for i: 0..b.vert_count - 1 {
        d := dot(b.verts[i], axis);
        low_b = smin(low_b, d);
        high_b = smax(high_b, d);
    }

    return high_a < low_b || high_b < low_a;
}

// Whether two convex polytopes share a point: no face axis of either, and no cross product of an
// edge of each (3D), leaves a gap between them.
separating_axis_overlap :: (a: Convex($N, $T), b: Convex(N, T)) -> bool {
    for i: 0..a.normal_count - 1 if axis_separates(a, b, a.normals[i]) return false;
    for i: 0..b.normal_count - 1 if axis_separates(a, b, b.normals[i]) return false;

    #if N == 3 {
        for i: 0..a.edge_count - 1 {
            for j: 0..b.edge_count - 1 {
                if axis_separates(a, b, cross(a.edges[i], b.edges[j])) return false;
            }
        }
    }

    return true;
}

// ---- Segment against other shapes ----

// Whether two 2D segments share a point, endpoints and overlaps included, by orientation signs.
segments_intersect_2d :: (a1: Vec(2, $T), b1: Vec(2, T), a2: Vec(2, T), b2: Vec(2, T)) -> bool {
    d1 := b1 - a1;
    d2 := b2 - a2;
    o1 := perp_dot(d1, a2 - a1);
    o2 := perp_dot(d1, b2 - a1);
    o3 := perp_dot(d2, a1 - a2);
    o4 := perp_dot(d2, b1 - a2);

    if (o1 > 0 && o2 > 0) || (o1 < 0 && o2 < 0) || (o3 > 0 && o4 > 0) || (o3 < 0 && o4 < 0) return false;

    if o1 == 0 && o2 == 0 && o3 == 0 && o4 == 0 {
        return smax(smin(a1.x, b1.x), smin(a2.x, b2.x)) <= smin(smax(a1.x, b1.x), smax(a2.x, b2.x))
            && smax(smin(a1.y, b1.y), smin(a2.y, b2.y)) <= smin(smax(a1.y, b1.y), smax(a2.y, b2.y));
    }

    return true;
}

// The square of the distance from the segment `a`-`b` to the shape (0 where they meet): the
// nearest of the endpoints' distances, the distance to every edge of a polytope, and 0 when the
// segment passes through it. This is exact because the nearest pair of points of a segment and a
// convex polytope is an endpoint against the polytope, or the segment's inside against an edge.
segment_distance_squared :: (a: $V/Vec, b: V, shape: $S) -> V.T {
    #if shape_kind(S) == .SEGMENT || shape_kind(S) == .CAPSULE {
        #if V.N == 2 {
            if segments_intersect_2d(a, b, shape.a, shape.b) return 0;
        }

        p, q := closest_between_segments(a, b, shape.a, shape.b);

        return distance_squared(p, q);
    } else #if shape_kind(S) == .TRIANGLE {
        best := smin(distance_squared_to(shape, a), distance_squared_to(shape, b));
        if best == 0 return 0;

        corners := V.[shape.a, shape.b, shape.c];

        for i: 0..2 {
            edge := Segment(V.N, V.T).{ corners[i], corners[(i + 1) % 3] };
            best = smin(best, segment_distance_squared(a, b, edge));
        }

        #if V.N == 3 {
            if segment_crosses_triangle(a, b, shape) return 0;
        }

        return best;
    } else {
        // A box: work in its own frame, where it is centered with sides along the axes.
        #if shape_kind(S) == .AABB {
            c := center(shape);
            h := half_extents(shape);
            axes := Mat(V.N, V.T).IDENTITY;
        } else {
            c := shape.center;
            h := shape.half_extents;
            axes := shape.axes;
        }

        inverse_axes := transpose(axes);
        la := inverse_axes * (a - c);
        lb := inverse_axes * (b - c);

        if segment_hits_centered_box(la, lb, h) return 0;

        clamped_a := clamp(la, -h, h);
        clamped_b := clamp(lb, -h, h);
        best := smin(distance_squared(la, clamped_a), distance_squared(lb, clamped_b));

        // Every edge: one axis runs from low to high, the others sit on a face side.
        for axis: 0..V.N - 1 {
            for side: 0..(1 << (V.N - 1)) - 1 {
                low: V;
                bit := 0;

                for j: 0..V.N - 1 {
                    if j == axis {
                        low.e[j] = -h.e[j];
                    } else {
                        low.e[j] = ifx (side >> bit) & 1 then h.e[j] else -h.e[j];
                        bit += 1;
                    }
                }

                high := low;
                high.e[axis] = h.e[axis];
                p, q := closest_between_segments(la, lb, low, high);

                best = smin(best, distance_squared(p, q));
            }
        }

        return best;
    }
}

// Whether the segment `a`-`b` meets the box centered at the origin with half sizes `h`.
segment_hits_centered_box :: (a: $V/Vec, b: V, h: V) -> bool {
    t_low: V.T = 0;
    t_high: V.T = 1;
    d := b - a;

    for i: 0..V.N - 1 {
        if d.e[i] == 0 {
            if a.e[i] < -h.e[i] || a.e[i] > h.e[i] return false;
        } else {
            t1 := (-h.e[i] - a.e[i]) / d.e[i];
            t2 := (h.e[i] - a.e[i]) / d.e[i];

            t_low = smax(t_low, smin(t1, t2));
            t_high = smin(t_high, smax(t1, t2));
            if t_low > t_high return false;
        }
    }

    return true;
}

// Whether the 3D segment `a`-`b` pierces the triangle (Moeller-Trumbore on the segment's
// parameter 0 to 1). A segment in the triangle's plane does not count; the edge distances cover it.
segment_crosses_triangle :: (a: Vec(3, $T), b: Vec(3, T), triangle: Triangle(3, T)) -> bool {
    direction := b - a;
    e1 := triangle.b - triangle.a;
    e2 := triangle.c - triangle.a;
    p := cross(direction, e2);
    determinant := dot(e1, p);

    if determinant == 0 return false;

    s := a - triangle.a;
    u := dot(s, p) / determinant;

    if u < 0 || u > 1 return false;

    q := cross(s, e1);
    v := dot(direction, q) / determinant;

    if v < 0 || u + v > 1 return false;

    t := dot(e2, q) / determinant;

    return t >= 0 && t <= 1;
}
