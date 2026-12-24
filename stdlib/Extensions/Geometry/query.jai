// Point queries: containment, closest points and distances.

// ---- Containment ----

// Whether the point is inside the shape, its surface included. `shape` is a [Sphere], [Aabb], [Obb] or
// [Capsule] (2D or 3D), a 2D [Triangle], or a [Frustum]. A 3D triangle is flat and holds no
// volume: ask [distance_to] for the distance instead. An empty box contains nothing, nor does a shape
// with a negative radius or half size, nor a degenerate 2D triangle.
//
// ```jai
// #import "Extensions/Linear";
// box := Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE };
// assert(contains(box, Vec3.{ 0.5, 1, 0 }) && !contains(box, Vec3.{ 0.5, 1.001, 0 }));
// t := Triangle2.{ a = Vec2.ZERO, b = Vec2.{ 4, 0 }, c = Vec2.{ 0, 4 } };
// assert(contains(t, Vec2.{ 1, 1 }) && !contains(t, Vec2.{ 3, 3 }));
// ```
contains :: (shape: $S, p: $V/Vec) -> bool #modify {
    kind := shape_kind(S);
    if kind == .SPHERE || kind == .AABB || kind == .OBB || kind == .CAPSULE || kind == .FRUSTUM {
        return point_matches(S, V, "contains");
    }

    if kind == .TRIANGLE && shape_dimension(S) == 2 return point_matches(S, V, "contains");

    return false, tprint("Geometry: contains takes a sphere, box, oriented box, capsule, 2D triangle or frustum and a point, not % and %", S, V);
} {
    #if shape_kind(S) == .SPHERE {
        return shape.radius >= 0 && distance_squared(shape.center, p) <= shape.radius * shape.radius;
    } else #if shape_kind(S) == .AABB {
        return all(less_eq(shape.min, p)) && all(less_eq(p, shape.max));
    } else #if shape_kind(S) == .OBB {
        local := transpose(shape.axes) * (p - shape.center);
        return all(less_eq(abs(local), shape.half_extents));
    } else #if shape_kind(S) == .CAPSULE {
        q := closest_on_segment(shape.a, shape.b, p);
        return shape.radius >= 0 && distance_squared(q, p) <= shape.radius * shape.radius;
    } else #if shape_kind(S) == .TRIANGLE {
        w, ok := barycentric(shape, p);
        return ok && w.x >= 0 && w.y >= 0 && w.z >= 0;
    } else {
        for shape.planes {
            if signed_distance(it, p) < 0 return false;
        }

        return true;
    }
}

// ---- Closest points ----

// The point of the shape nearest to `p`. For a solid shape ([Sphere], [Aabb], [Obb], [Capsule],
// [Triangle]) a point inside it is its own closest point, and one outside gets a point on the
// surface. A [Segment], a [Ray] and a [Plane] are thin: the closest point is on the segment, on
// the ray or on the plane (the foot of the perpendicular). A ray's closest point to a point behind
// its origin is the origin; a degenerate segment or triangle gives the nearest corner or edge
// point; an empty box gives `p`.
//
// ```jai
// #import "Extensions/Linear";
// s := Sphere3.{ center = Vec3.ZERO, radius = 2 };
// assert(closest_point(s, Vec3.{ 5, 0, 0 }) == Vec3.{ 2, 0, 0 });
// assert(closest_point(s, Vec3.{ 1, 0, 0 }) == Vec3.X);
// box := Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE };
// assert(closest_point(box, Vec3.{ 3, 0.5, -2 }) == Vec3.{ 1, 0.5, 0 });
// seg := Segment3.{ a = Vec3.ZERO, b = Vec3.{ 4, 0, 0 } };
// assert(closest_point(seg, Vec3.{ 9, 1, 0 }) == Vec3.{ 4, 0, 0 });
// ```
closest_point :: (shape: $S, p: $V/Vec) -> V #modify {
    kind := shape_kind(S);
    if kind == .NONE || kind == .FRUSTUM {
        return false, tprint("Geometry: closest_point takes a sphere, box, oriented box, capsule, segment, triangle, plane or ray and a point, not % and %", S, V);
    }

    return point_matches(S, V, "closest_point");
} {
    #if shape_kind(S) == .SPHERE {
        return closest_on_sphere(shape.center, shape.radius, p);
    } else #if shape_kind(S) == .AABB {
        if is_empty(shape) return p;
        return clamp(p, shape.min, shape.max);
    } else #if shape_kind(S) == .OBB {
        local := transpose(shape.axes) * (p - shape.center);
        return shape.center + shape.axes * clamp(local, -shape.half_extents, shape.half_extents);
    } else #if shape_kind(S) == .CAPSULE {
        return closest_on_sphere(closest_on_segment(shape.a, shape.b, p), shape.radius, p);
    } else #if shape_kind(S) == .SEGMENT {
        return closest_on_segment(shape.a, shape.b, p);
    } else #if shape_kind(S) == .TRIANGLE {
        return closest_on_triangle(shape.a, shape.b, shape.c, p);
    } else #if shape_kind(S) == .PLANE {
        return p - shape.normal * signed_distance(shape, p);
    } else {
        d := dot(shape.direction, shape.direction);
        if d == 0 return shape.origin;
        return shape.origin + shape.direction * smax(dot(p - shape.origin, shape.direction) / d, 0);
    }
}

// The distance from `p` to the shape, which is 0 for a point inside a solid shape: the length of
// the vector from `p` to [closest_point]. `shape` is as for [closest_point].
//
// ```jai
// #import "Extensions/Linear";
// c := Capsule3.{ a = Vec3.ZERO, b = Vec3.{ 0, 2, 0 }, radius = 1 };
// assert(distance_to(c, Vec3.{ 4, 1, 0 }) == 3 && distance_to(c, Vec3.{ 0.5, 1, 0 }) == 0);
// ```
distance_to :: (shape: $S, p: $V/Vec) -> V.T #modify {
    kind := shape_kind(S);
    if kind == .NONE || kind == .FRUSTUM {
        return false, tprint("Geometry: distance_to takes a sphere, box, oriented box, capsule, segment, triangle, plane or ray and a point, not % and %", S, V);
    }

    return point_matches(S, V, "distance_to");
} {
    return root(distance_squared_to(shape, p));
}

// The square of [distance_to], without the square root.
//
// ```jai
// #import "Extensions/Linear";
// s := Sphere3.{ center = Vec3.ZERO, radius = 1 };
// assert(distance_squared_to(s, Vec3.{ 3, 0, 0 }) == 4);
// ```
distance_squared_to :: (shape: $S, p: $V/Vec) -> V.T #modify {
    kind := shape_kind(S);
    if kind == .NONE || kind == .FRUSTUM {
        return false, tprint("Geometry: distance_squared_to takes a sphere, box, oriented box, capsule, segment, triangle, plane or ray and a point, not % and %", S, V);
    }

    return point_matches(S, V, "distance_squared_to");
} {
    return distance_squared(closest_point(shape, p), p);
}

// ---- Between segments ----

// The pair of points, one on each segment, that are nearest to each other, as `(point_a, point_b)`.
// The segments may cross (the points then coincide, up to rounding in 3D), be parallel (any pair
// at the nearest distance is correct, and the one returned is not specified), or be degenerate
// points.
//
// ```jai
// #import "Extensions/Linear";
// a := Segment3.{ a = Vec3.{ -1, 0, 0 }, b = Vec3.{ 1, 0, 0 } };
// b := Segment3.{ a = Vec3.{ 0, 1, -1 }, b = Vec3.{ 0, 1, 1 } };
// p, q := closest_points(a, b);
// assert(p == Vec3.ZERO && q == Vec3.Y);
// ```
closest_points :: (first: $S/Segment, second: S) -> Vec(S.N, S.T), Vec(S.N, S.T) {
    return closest_between_segments(first.a, first.b, second.a, second.b);
}

// The distance between the nearest points of two segments.
//
// ```jai
// #import "Extensions/Linear";
// a := Segment3.{ a = Vec3.{ -1, 0, 0 }, b = Vec3.{ 1, 0, 0 } };
// b := Segment3.{ a = Vec3.{ 0, 1, -1 }, b = Vec3.{ 0, 1, 1 } };
// assert(distance_between(a, b) == 1);
// ```
distance_between :: (first: $S/Segment, second: S) -> S.T {
    p, q := closest_points(first, second);
    return distance(p, q);
}

#scope_module

// Whether the vector type `V` is a point of the shape's dimension and float type.
point_matches :: (S: Type, V: Type, what: string) -> bool, string {
    if shape_dimension(S) != lane_count(V) || shape_element(S) != element_of(V) {
        return false, tprint("Geometry: % of a % takes a %-element point of %, not %", what, S, shape_dimension(S), shape_element(S), V);
    }

    return true, "";
}

// The parameter in 0..1 of the point of segment `a`-`b` nearest to `p`. A degenerate segment gives 0.
segment_parameter :: inline (a: $V/Vec, b: V, p: V) -> V.T {
    ab := b - a;
    d := dot(ab, ab);
    if d == 0 return 0;
    return sclamp(dot(p - a, ab) / d, 0, 1);
}

closest_on_segment :: inline (a: $V/Vec, b: V, p: V) -> V {
    return a + (b - a) * segment_parameter(a, b, p);
}

// The point of the solid ball around `c` nearest to `p`.
closest_on_sphere :: inline (c: $V/Vec, radius: V.T, p: V) -> V {
    d := p - c;
    l2 := dot(d, d);
    if l2 <= radius * radius return p;
    return c + d * (radius / root(l2));
}

// The point of triangle `a`, `b`, `c` nearest to `p`, by the region tests of Ericson's Real-Time
// Collision Detection (which work in any dimension).
closest_on_triangle :: (a: $V/Vec, b: V, c: V, p: V) -> V {
    ab := b - a;
    ac := c - a;
    ap := p - a;
    d1 := dot(ab, ap);
    d2 := dot(ac, ap);

    if d1 <= 0 && d2 <= 0 return a;

    bp := p - b;
    d3 := dot(ab, bp);
    d4 := dot(ac, bp);

    if d3 >= 0 && d4 <= d3 return b;

    vc := d1 * d4 - d3 * d2;
    if vc <= 0 && d1 >= 0 && d3 <= 0 && d1 != d3 return a + ab * (d1 / (d1 - d3));

    cp := p - c;
    d5 := dot(ab, cp);
    d6 := dot(ac, cp);

    if d6 >= 0 && d5 <= d6 return c;

    vb := d5 * d2 - d1 * d6;
    if vb <= 0 && d2 >= 0 && d6 <= 0 && d2 != d6 return a + ac * (d2 / (d2 - d6));

    va := d3 * d6 - d5 * d4;
    if va <= 0 && d4 - d3 >= 0 && d5 - d6 >= 0 && (d4 - d3) + (d5 - d6) != 0 return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));

    total := va + vb + vc;

    if total > 0 {
        return a + ab * (vb / total) + ac * (vc / total);
    }

    // Collinear corners: the nearest point is on one of the three edges.
    best := closest_on_segment(a, b, p);
    other := closest_on_segment(b, c, p);

    if distance_squared(other, p) < distance_squared(best, p) best = other;

    other = closest_on_segment(c, a, p);
    if distance_squared(other, p) < distance_squared(best, p) best = other;

    return best;
}

// Keeps the nearer of two candidate point pairs.
keep_nearer :: inline (p: $V/Vec, q: V, best_p: *V, best_q: *V, best: *V.T) {
    d := distance_squared(p, q);

    if d < best.* {
        best_p.* = p;
        best_q.* = q;
        best.* = d;
    }
}

// The nearest pair of points of segments `a1`-`b1` and `a2`-`b2`: the best of the four endpoint
// projections and, when the lines are not parallel, the interior solution if it lies on both segments.
closest_between_segments :: (a1: $V/Vec, b1: V, a2: V, b2: V) -> V, V {
    best_p := a1;
    best_q := closest_on_segment(a2, b2, a1);
    best := distance_squared(best_p, best_q);

    keep_nearer(b1, closest_on_segment(a2, b2, b1), *best_p, *best_q, *best);
    keep_nearer(closest_on_segment(a1, b1, a2), a2, *best_p, *best_q, *best);
    keep_nearer(closest_on_segment(a1, b1, b2), b2, *best_p, *best_q, *best);

    d1 := b1 - a1;
    d2 := b2 - a2;
    r := a1 - a2;
    e := dot(d2, d2);

    if e > 0 {
        f := dot(d2, r);
        b := dot(d1, d2);
        // The parts of `d1` and `r` across the second segment. For segments at a small angle, the square of that angle
        // is lost in `dot(d1, d1) * e - b * b`, which holds only the rounding of its two terms.
        across := d1 - d2 * (b / e);
        length_squared := dot(across, across);

        if length_squared > 0 {
            s := -dot(across, r - d2 * (f / e)) / length_squared;

            if s >= 0 && s <= 1 {
                t := (b * s + f) / e;
                if t >= 0 && t <= 1 keep_nearer(a1 + d1 * s, a2 + d2 * t, *best_p, *best_q, *best);
            }
        }
    }

    return best_p, best_q;
}
