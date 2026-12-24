// Ray casts: the first point where a ray meets a shape.

// The first point where the ray meets the shape, as `(hit, ok)`; `ok` is false when it does not
// (and the hit is zero). `max_distance` limits the search: a hit farther than that is a miss. It
// takes a [Sphere], [Aabb], [Obb], [Capsule], [Plane] or [Triangle] (2D or 3D), a 2D [Segment] and a
// [Frustum].
//
// The [Hit] holds the `distance` (in lengths of `ray.direction`, so it is a distance when the
// direction is a unit vector), the `point` and the surface `normal`, a unit vector that faces
// against the ray.
//
// Edge cases:
//
// - A ray that starts inside a solid shape or on its surface (a sphere, box, capsule, 2D triangle or
//   frustum) hits at distance 0 with `point` the origin and a zero `normal`. For the point where it
//   leaves, use [ray_interval].
// - A ray that only grazes a shape (touches a box edge or a sphere's rim) hits: shapes are closed.
// - A ray parallel to a [Plane], a 2D [Segment] or a 3D [Triangle] misses, even when it lies in it,
//   since it has no single entry point. A ray that starts on one of them hits at distance 0, with
//   the normal facing the side the ray comes from (a ray lying in a plane faces the normal of the
//   plane).
// - A 3D [Triangle], a 2D [Segment] and a [Plane] are two-sided. The normal of a 3D triangle hit is
//   the triangle's [normal], flipped to face the ray. A 2D triangle is a solid region, whichever way
//   its corners run, and a degenerate one is never hit.
// - A 3D [Segment] is not taken: a ray meets it only by coincidence. Use a thin [Capsule].
// - A ray with a zero direction is a point: it hits at distance 0 when the point is inside a
//   solid shape or on a plane, and otherwise misses.
// - An empty box, and a negative `max_distance`, are never hit. A negative radius is never hit.
//
// ```jai
// #import "Extensions/Linear";
// ray := Ray3.{ origin = Vec3.{ 0, 0, 10 }, direction = Vec3.NEG_Z };
// hit, ok := raycast(ray, Aabb3.{ min = Vec3.NEG_ONE, max = Vec3.ONE });
// assert(ok && hit.distance == 9 && hit.point == Vec3.{ 0, 0, 1 } && hit.normal == Vec3.Z);
// _, missed := raycast(ray, Sphere3.{ center = Vec3.{ 5, 0, 0 }, radius = 1 });
// assert(!missed);
// _, too_far := raycast(ray, Aabb3.{ min = Vec3.NEG_ONE, max = Vec3.ONE }, 5);
// assert(!too_far);
// ```
raycast :: (ray: $R/Ray, shape: $S, max_distance: R.T = Math.FLOAT32_INFINITY) -> Hit(R.N, R.T), bool #modify {
    kind := shape_kind(S);
    if kind != .SPHERE && kind != .AABB && kind != .OBB && kind != .CAPSULE && kind != .PLANE && kind != .TRIANGLE && kind != .SEGMENT && kind != .FRUSTUM {
        return false, tprint("Geometry: raycast takes a sphere, box, oriented box, capsule, plane, triangle, 2D segment or frustum, not %", S);
    }

    if kind == .SEGMENT && shape_dimension(S) != 2 return false, "Geometry: a ray meets a 3D segment only by coincidence; raycast a thin Capsule instead";

    return shapes_agree(R, S, "raycast");
} {
    miss: Hit(R.N, R.T);
    if max_distance < 0 return miss, false;

    #if shape_kind(S) == .PLANE {
        return raycast_plane(ray, shape, max_distance);
    } else #if shape_kind(S) == .SEGMENT {
        return raycast_segment_2d(ray, shape, max_distance);
    } else #if shape_kind(S) == .TRIANGLE {
        #if R.N == 2 {
            planes, valid := triangle_planes(shape);
            if !valid return miss, false;
            t_in, t_out, outward, ok := planes_interval(ray.origin, ray.direction, planes);
            return solid_hit(ray, max_distance, t_in, ok, outward);
        } else {
            return raycast_triangle(ray, shape, max_distance);
        }
    } else #if shape_kind(S) == .FRUSTUM {
        t_in, t_out, outward, ok := planes_interval(ray.origin, ray.direction, shape.planes);
        return solid_hit(ray, max_distance, t_in, ok, outward);
    } else #if shape_kind(S) == .AABB {
        if is_empty(shape) return miss, false;
        t_in, t_out, axis, sign, ok := slab_interval(ray.origin, ray.direction, shape.min, shape.max);
        return solid_hit(ray, max_distance, t_in, ok, ifx axis >= 0 then unit_vector(R.N, R.T, axis, sign) else miss.normal);
    } else #if shape_kind(S) == .OBB {
        local_origin := transpose(shape.axes) * (ray.origin - shape.center);
        local_direction := transpose(shape.axes) * ray.direction;
        t_in, t_out, axis, sign, ok := slab_interval(local_origin, local_direction, -shape.half_extents, shape.half_extents);
        return solid_hit(ray, max_distance, t_in, ok, ifx axis >= 0 then shape.axes * unit_vector(R.N, R.T, axis, sign) else miss.normal);
    } else #if shape_kind(S) == .SPHERE {
        t_in, t_out, ok := sphere_interval(ray.origin, ray.direction, shape.center, shape.radius);
        point := ray.origin + ray.direction * t_in;
        outward := normalize_or_zero(point - shape.center);
        return solid_hit(ray, max_distance, t_in, ok, outward);
    } else {
        t_in, t_out, ok := capsule_interval(ray.origin, ray.direction, shape.a, shape.b, shape.radius);
        point := ray.origin + ray.direction * t_in;
        outward := normalize_or_zero(point - closest_on_segment(shape.a, shape.b, point));
        return solid_hit(ray, max_distance, t_in, ok, outward);
    }
}

// The range of ray parameters `t` where the ray is inside the shape, as `(enter, exit, ok)`: the
// ray is inside for `t` from `enter` to `exit` (in lengths of `ray.direction`). `enter` is negative
// when the ray starts inside the shape. `ok` is false when the ray never meets the shape, or
// the shape lies wholly behind the origin. It takes a [Sphere], [Aabb], [Obb] or [Capsule], a 2D
// [Triangle] and a [Frustum]. This is how to find where a ray leaves a shape.
//
// ```jai
// #import "Extensions/Linear";
// ray := Ray3.{ origin = Vec3.{ -5, 0, 0 }, direction = Vec3.X };
// enter, exit, ok := ray_interval(ray, Sphere3.{ center = Vec3.ZERO, radius = 2 });
// assert(ok && enter == 3 && exit == 7);
// inside := Ray3.{ origin = Vec3.ZERO, direction = Vec3.X };
// enter2, exit2, ok2 := ray_interval(inside, Sphere3.{ center = Vec3.ZERO, radius = 2 });
// assert(ok2 && enter2 == -2 && exit2 == 2);
// ```
ray_interval :: (ray: $R/Ray, shape: $S) -> R.T, R.T, bool #modify {
    kind := shape_kind(S);
    if kind != .SPHERE && kind != .AABB && kind != .OBB && kind != .CAPSULE && kind != .TRIANGLE && kind != .FRUSTUM {
        return false, tprint("Geometry: ray_interval takes a sphere, box, oriented box, capsule, 2D triangle or frustum, not %", S);
    }

    if kind == .TRIANGLE && shape_dimension(S) != 2 return false, "Geometry: a 3D triangle is flat and has no interval; use raycast";

    return shapes_agree(R, S, "ray_interval");
} {
    #if shape_kind(S) == .SPHERE {
        return sphere_interval(ray.origin, ray.direction, shape.center, shape.radius);
    } else #if shape_kind(S) == .AABB {
        if is_empty(shape) return 0, 0, false;
        t_in, t_out, axis, sign, ok := slab_interval(ray.origin, ray.direction, shape.min, shape.max);
        return t_in, t_out, ok;
    } else #if shape_kind(S) == .OBB {
        t_in, t_out, axis, sign, ok := slab_interval(transpose(shape.axes) * (ray.origin - shape.center), transpose(shape.axes) * ray.direction, -shape.half_extents, shape.half_extents);
        return t_in, t_out, ok;
    } else #if shape_kind(S) == .TRIANGLE {
        planes, valid := triangle_planes(shape);
        if !valid return 0, 0, false;
        t_in, t_out, outward, ok := planes_interval(ray.origin, ray.direction, planes);
        return t_in, t_out, ok;
    } else #if shape_kind(S) == .FRUSTUM {
        t_in, t_out, outward, ok := planes_interval(ray.origin, ray.direction, shape.planes);
        return t_in, t_out, ok;
    } else {
        return capsule_interval(ray.origin, ray.direction, shape.a, shape.b, shape.radius);
    }
}

#scope_module

// The hit for a solid shape from its interval start `t_in`: at 0 with no normal when the ray starts
// inside, otherwise at `t_in` with `normal`.
solid_hit :: (ray: $R/Ray, max_distance: R.T, t_in: R.T, ok: bool, normal: Vec(R.N, R.T)) -> Hit(R.N, R.T), bool {
    hit: Hit(R.N, R.T);
    if !ok return hit, false;

    if t_in < 0 {
        hit.point = ray.origin;
        return hit, true;
    }

    if t_in > max_distance return hit, false;

    hit.distance = t_in;
    hit.point = ray.origin + ray.direction * t_in;
    hit.normal = normal;

    return hit, true;
}

// The interval of the ray `o + d t` inside the region where `signed_distance` is at least 0 for every
// plane, with the outward normal of the plane it enters through (zero when it never enters one). A
// plane the ray runs along holds it or rules it out by where the origin is.
planes_interval :: (o: Vec($N, $T), d: Vec(N, T), planes: [] Plane(N, T)) -> T, T, Vec(N, T), bool {
    t_in := -infinity(T);
    t_out := infinity(T);
    outward: Vec(N, T);

    for planes {
        height := signed_distance(it, o);
        slope := dot(it.normal, d);

        if slope == 0 {
            if height < 0 return 0, 0, outward, false;
            continue;
        }

        t := -height / slope;

        if slope > 0 {
            if t > t_in {
                t_in = t;
                outward = -it.normal;
            }
        } else {
            t_out = smin(t_out, t);
        }
    }

    return t_in, t_out, outward, t_in <= t_out && t_out >= 0;
}

// The three inward-facing edge lines of a 2D triangle of either winding, and false when it has no area.
triangle_planes :: (triangle: Triangle(2, $T)) -> [3] Plane(2, T), bool {
    planes: [3] Plane(2, T);
    turn := perp_dot(triangle.b - triangle.a, triangle.c - triangle.a);

    if turn == 0 return planes, false;

    corners := Vec(2, T).[triangle.a, triangle.b, triangle.c];
    side: T = ifx turn > 0 then 1 else -1;

    for i: 0..2 {
        start := corners[i];
        n := normalize_or_zero(perp(corners[(i + 1) % 3] - start)) * side;
        planes[i] = .{ n, dot(n, start) };
    }

    return planes, true;
}

unit_vector :: ($N: int, $T: Type, axis: int, sign: T) -> Vec(N, T) {
    result: Vec(N, T);
    result.e[axis] = sign;
    return result;
}

// The interval of the ray `o + d t` inside the box `low`..`high`, with the axis and the sign of
// the normal (+1 or -1) of the face it enters through (axis -1 when it never enters one:
// unbounded or starting inside every slab).
slab_interval :: (o: $V/Vec, d: V, low: V, high: V) -> V.T, V.T, int, V.T, bool {
    t_in := -infinity(V.T);
    t_out := infinity(V.T);
    axis := -1;
    sign: V.T = 0;

    for i: 0..V.N - 1 {
        if d.e[i] == 0 {
            if o.e[i] < low.e[i] || o.e[i] > high.e[i] return 0, 0, -1, 0, false;
        } else {
            t1 := (low.e[i] - o.e[i]) / d.e[i];
            t2 := (high.e[i] - o.e[i]) / d.e[i];
            face_sign: V.T = -1;

            if t1 > t2 {
                swap := t1;
                t1 = t2;
                t2 = swap;
                face_sign = 1;
            }

            if t1 > t_in {
                t_in = t1;
                axis = i;
                sign = face_sign;
            }

            t_out = smin(t_out, t2);
        }
    }

    ok := t_in <= t_out && t_out >= 0;

    return t_in, t_out, axis, sign, ok;
}

// The interval of the whole line `o + d t` inside the ball around `c`, and whether there is one.
sphere_line_interval :: (o: $V/Vec, d: V, c: V, r: V.T) -> V.T, V.T, bool {
    m := o - c;
    cc := dot(m, m) - r * r;
    a := dot(d, d);

    if r < 0 return 0, 0, false;

    if a == 0 {
        if cc <= 0 return -infinity(V.T), infinity(V.T), true;
        return 0, 0, false;
    }

    b := dot(m, d);

    // The discriminant comes from the part of `m` across the line: `b * b - a * cc` loses the radius
    // in the rounding of two large numbers when the origin is far from the ball.
    across := m - d * (b / a);
    discriminant := a * (r * r - dot(across, across));

    if discriminant < 0 return 0, 0, false;

    s := root(discriminant);

    // Add like signs for one root; the other follows from their product, `cc / a`.
    q := ifx b < 0 then s - b else -b - s;

    if q == 0 return 0, 0, true;

    t1 := q / a;
    t2 := cc / q;

    return smin(t1, t2), smax(t1, t2), true;
}

// The interval of the ray `o + d t` (`t >= 0`) inside the ball around `c`.
sphere_interval :: (o: $V/Vec, d: V, c: V, r: V.T) -> V.T, V.T, bool {
    t_in, t_out, found := sphere_line_interval(o, d, c, r);
    return t_in, t_out, found && t_out >= 0;
}

// The interval of the ray `o + d t` inside the capsule of the segment `a`-`b` and radius `r`: the
// union of the finite cylinder and the two end balls, which is one interval.
capsule_interval :: (o: $V/Vec, d: V, a: V, b: V, r: V.T) -> V.T, V.T, bool {
    ab := b - a;
    ab2 := dot(ab, ab);

    if ab2 == 0 return sphere_interval(o, d, a, r);
    if r < 0 return 0, 0, false;

    m := o - a;
    ms := dot(m, ab) / ab2;
    ds := dot(d, ab) / ab2;

    // The part of the ray between the two cap planes.
    slab_low := -infinity(V.T);
    slab_high := infinity(V.T);

    if ds == 0 {
        if ms < 0 || ms > 1 {
            slab_low = 1;
            slab_high = 0;
        }
    } else {
        t1 := -ms / ds;
        t2 := (1 - ms) / ds;
        slab_low = smin(t1, t2);
        slab_high = smax(t1, t2);
    }

    // The part of the ray within the radius of the axis.
    mp := m - ab * ms;
    dp := d - ab * ds;
    cyl_low, cyl_high, within := sphere_line_interval(mp, dp, V.{}, r);

    if !within {
        cyl_low = 1;
        cyl_high = 0;
    }

    low := smax(slab_low, cyl_low);
    high := smin(slab_high, cyl_high);
    found := low <= high;

    for end: 0..1 {
        t_in, t_out, exists := sphere_line_interval(o, d, ifx end == 0 then a else b, r);

        if exists {
            if !found {
                low = t_in;
                high = t_out;
                found = true;
            } else {
                low = smin(low, t_in);
                high = smax(high, t_out);
            }
        }
    }

    return low, high, found && high >= 0;
}

raycast_plane :: (ray: $R/Ray, plane: Plane(R.N, R.T), max_distance: R.T) -> Hit(R.N, R.T), bool {
    hit: Hit(R.N, R.T);
    height := signed_distance(plane, ray.origin);
    slope := dot(plane.normal, ray.direction);

    if height == 0 {
        hit.point = ray.origin;
        hit.normal = ifx slope > 0 then -plane.normal else plane.normal;
        return hit, true;
    }

    if slope == 0 return hit, false;

    t := -height / slope;
    if t < 0 || t > max_distance return hit, false;

    hit.distance = t;
    hit.point = ray.origin + ray.direction * t;
    hit.normal = ifx height > 0 then plane.normal else -plane.normal;

    return hit, true;
}

raycast_segment_2d :: (ray: $R/Ray, segment: Segment(2, R.T), max_distance: R.T) -> Hit(2, R.T), bool {
    hit: Hit(2, R.T);
    edge := segment.b - segment.a;
    turn := perp_dot(ray.direction, edge);

    if turn == 0 return hit, false;

    gap := segment.a - ray.origin;
    t := perp_dot(gap, edge) / turn;
    s := perp_dot(gap, ray.direction) / turn;

    if t < 0 || t > max_distance || s < 0 || s > 1 return hit, false;

    n := normalize_or_zero(perp(edge));

    hit.distance = t;
    hit.point = ray.origin + ray.direction * t;
    hit.normal = ifx dot(n, ray.direction) > 0 then -n else n;

    return hit, true;
}

raycast_triangle :: (ray: $R/Ray, triangle: Triangle(R.N, R.T), max_distance: R.T) -> Hit(R.N, R.T), bool {
    hit: Hit(R.N, R.T);
    e1 := triangle.b - triangle.a;
    e2 := triangle.c - triangle.a;
    p := cross(ray.direction, e2);
    determinant := dot(e1, p);

    if determinant == 0 return hit, false;

    s := ray.origin - triangle.a;
    u := dot(s, p) / determinant;

    if u < 0 || u > 1 return hit, false;

    q := cross(s, e1);
    v := dot(ray.direction, q) / determinant;

    if v < 0 || u + v > 1 return hit, false;

    t := dot(e2, q) / determinant;
    if t < 0 || t > max_distance return hit, false;

    n := normalize_or_zero(cross(e1, e2));

    hit.distance = t;
    hit.point = ray.origin + ray.direction * t;
    hit.normal = ifx dot(n, ray.direction) > 0 then -n else n;

    return hit, true;
}
