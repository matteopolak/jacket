// Random shapes for the property tests, and independent formulations to compare the module with.
// Values stay in ranges where float32 is accurate: positions in [-10, 10], sizes in [0.1, 4].
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Math";

uniform :: (rng: *Rng, low: float64, high: float64) -> float64 {
    return low + (high - low) * rng_unit(rng);
}

any_vec3 :: (rng: *Rng) -> Vec3 {
    return .{ cast(float) uniform(rng, -10, 10), cast(float) uniform(rng, -10, 10), cast(float) uniform(rng, -10, 10) };
}

any_vec2 :: (rng: *Rng) -> Vec2 {
    return .{ cast(float) uniform(rng, -10, 10), cast(float) uniform(rng, -10, 10) };
}

any_dvec3 :: (rng: *Rng) -> DVec3 {
    return .{ uniform(rng, -10, 10), uniform(rng, -10, 10), uniform(rng, -10, 10) };
}

any_direction :: (rng: *Rng) -> Vec3 {
    return normalize_or(any_vec3(rng), Vec3.Y);
}

any_aabb3 :: (rng: *Rng) -> Aabb3 {
    c := any_vec3(rng);
    h := Vec3.{ cast(float) uniform(rng, 0.1, 4), cast(float) uniform(rng, 0.1, 4), cast(float) uniform(rng, 0.1, 4) };
    return .{ c - h, c + h };
}

any_aabb2 :: (rng: *Rng) -> Aabb2 {
    c := any_vec2(rng);
    h := Vec2.{ cast(float) uniform(rng, 0.1, 4), cast(float) uniform(rng, 0.1, 4) };
    return .{ c - h, c + h };
}

any_daabb3 :: (rng: *Rng) -> DAabb3 {
    c := any_dvec3(rng);
    h := DVec3.{ uniform(rng, 0.1, 4), uniform(rng, 0.1, 4), uniform(rng, 0.1, 4) };
    return .{ c - h, c + h };
}

any_quat :: (rng: *Rng) -> Quat {
    return from_axis_angle(Quat, any_direction(rng), cast(float) uniform(rng, -PI, PI));
}

any_obb3 :: (rng: *Rng) -> Obb3 {
    return .{
        center = any_vec3(rng),
        half_extents = .{ cast(float) uniform(rng, 0.1, 4), cast(float) uniform(rng, 0.1, 4), cast(float) uniform(rng, 0.1, 4) },
        axes = from_quat(Mat3, any_quat(rng)),
    };
}

any_obb2 :: (rng: *Rng) -> Obb2 {
    return .{
        center = any_vec2(rng),
        half_extents = .{ cast(float) uniform(rng, 0.1, 4), cast(float) uniform(rng, 0.1, 4) },
        axes = rotation(Mat2, cast(float) uniform(rng, -PI, PI)),
    };
}

any_sphere3 :: (rng: *Rng) -> Sphere3 {
    return .{ any_vec3(rng), cast(float) uniform(rng, 0.1, 4) };
}

any_sphere2 :: (rng: *Rng) -> Sphere2 {
    return .{ any_vec2(rng), cast(float) uniform(rng, 0.1, 4) };
}

any_capsule3 :: (rng: *Rng) -> Capsule3 {
    return .{ any_vec3(rng), any_vec3(rng), cast(float) uniform(rng, 0.1, 3) };
}

any_segment3 :: (rng: *Rng) -> Segment3 {
    return .{ any_vec3(rng), any_vec3(rng) };
}

any_segment2 :: (rng: *Rng) -> Segment2 {
    return .{ any_vec2(rng), any_vec2(rng) };
}

any_triangle3 :: (rng: *Rng) -> Triangle3 {
    return .{ any_vec3(rng), any_vec3(rng), any_vec3(rng) };
}

any_triangle2 :: (rng: *Rng) -> Triangle2 {
    return .{ any_vec2(rng), any_vec2(rng), any_vec2(rng) };
}

any_ray3 :: (rng: *Rng) -> Ray3 {
    return .{ any_vec3(rng), any_direction(rng) };
}

any_dray3 :: (rng: *Rng) -> DRay3 {
    return .{ convert(DVec3, any_vec3(rng)), convert(DVec3, any_direction(rng)) };
}

any_ray2 :: (rng: *Rng) -> Ray2 {
    return .{ any_vec2(rng), normalize_or(any_vec2(rng), Vec2.X) };
}

// ---- Independent formulations ----

// The corners of a 3D oriented box.
obb_corners :: (b: Obb3) -> [8] Vec3 {
    result: [8] Vec3;

    for k: 0..7 {
        local := Vec3.{ ifx k & 1 then b.half_extents.x else -b.half_extents.x, ifx k & 2 then b.half_extents.y else -b.half_extents.y, ifx k & 4 then b.half_extents.z else -b.half_extents.z };
        result[k] = b.center + b.axes * local;
    }

    return result;
}

// The twelve edges of a 3D oriented box as corner index pairs.
BOX_EDGES :: int.[0, 1, 2, 3, 4, 5, 6, 7, 0, 2, 1, 3, 4, 6, 5, 7, 0, 4, 1, 5, 2, 6, 3, 7];

// Whether a segment touches a solid, found by casting a ray along it.
segment_touches_obb :: (a: Vec3, b: Vec3, box: Obb3) -> bool {
    length := distance(a, b);
    if length == 0 return contains(box, a);
    _, ok := raycast(Ray3.{ a, (b - a) / length }, box, length);
    return ok;
}

// Whether two 2D segments share a point, from the signs of cross products taken in float64, where
// the products of float32 coordinates are exact. A distance threshold is no test: crossing float32
// segments ten units long have closest points about 1.0e-6 apart from rounding.
segments_touch :: (p: Vec2, q: Vec2, r: Vec2, s: Vec2) -> bool {
    side :: (a: Vec2, b: Vec2, c: Vec2) -> float64 {
        return (cast(float64) b.x - a.x) * (cast(float64) c.y - a.y) - (cast(float64) b.y - a.y) * (cast(float64) c.x - a.x);
    }

    within :: (a: Vec2, b: Vec2, c: Vec2) -> bool {
        return min(a.x, b.x) <= c.x && c.x <= max(a.x, b.x) && min(a.y, b.y) <= c.y && c.y <= max(a.y, b.y);
    }

    d1, d2 := side(r, s, p), side(r, s, q);
    d3, d4 := side(p, q, r), side(p, q, s);

    if ((d1 > 0 && d2 < 0) || (d1 < 0 && d2 > 0)) && ((d3 > 0 && d4 < 0) || (d3 < 0 && d4 > 0)) return true;

    return (d1 == 0 && within(r, s, p)) || (d2 == 0 && within(r, s, q)) || (d3 == 0 && within(p, q, r)) || (d4 == 0 && within(p, q, s));
}

// The ray against the six face planes of a box: the nearest point on a face the ray reaches, or the
// origin itself if it starts inside.
face_ray_aabb :: (ray: $R/Ray, box: Aabb(R.N, R.T)) -> bool, R.T {
    inside := true;

    for i: 0..R.N - 1 {
        if ray.origin.e[i] < box.min.e[i] || ray.origin.e[i] > box.max.e[i] inside = false;
    }

    if inside return true, 0;

    best: R.T = 0;
    found := false;

    for axis: 0..R.N - 1 {
        if ray.direction.e[axis] == 0 continue;

        for side: 0..1 {
            face := ifx side == 0 then box.min.e[axis] else box.max.e[axis];
            t := (face - ray.origin.e[axis]) / ray.direction.e[axis];

            if t < 0 continue;

            p := ray.origin + ray.direction * t;
            on_face := true;

            for j: 0..R.N - 1 {
                if j != axis && (p.e[j] < box.min.e[j] || p.e[j] > box.max.e[j]) on_face = false;
            }

            if on_face && (!found || t < best) {
                best = t;
                found = true;
            }
        }
    }

    return found, best;
}

// Whether the ray passes the box's surface so closely that rounding decides if it hits: a box smaller by
// the rounding of the coordinates and one larger by it answer differently. Two computations of such a
// ray may disagree.
grazes_aabb :: (ray: $R/Ray, box: Aabb(R.N, R.T)) -> bool {
    scale: R.T = 1;

    for i: 0..R.N - 1 {
        scale = max(scale, abs(ray.origin.e[i]), abs(box.min.e[i]), abs(box.max.e[i]));
    }

    // 32 units in the last place of the largest coordinate.
    epsilon: R.T = ifx R.T == float64 then 2.220446049250313e-16 else 1.1920929e-7;
    slack := 32 * epsilon * scale;
    smaller, larger := box, box;

    for i: 0..R.N - 1 {
        smaller.min.e[i] += slack;
        smaller.max.e[i] -= slack;
        larger.min.e[i] -= slack;
        larger.max.e[i] += slack;
    }

    in_smaller := face_ray_aabb(ray, smaller);
    in_larger := face_ray_aabb(ray, larger);

    return in_smaller != in_larger;
}

// The distance from a point to a box, one axis at a time.
axis_distance_to_aabb :: (p: Vec3, box: Aabb3) -> float {
    sum: float = 0;

    for i: 0..2 {
        d: float = 0;
        if p.e[i] < box.min.e[i] d = box.min.e[i] - p.e[i];
        else if p.e[i] > box.max.e[i] d = p.e[i] - box.max.e[i];
        sum += d * d;
    }

    return sqrt(sum);
}

// The least distance from a point to a convex function's minimum along a segment, by ternary search:
// the distance from a point set that is convex is a convex function of the segment parameter.
minimum_along :: (a: Vec3, b: Vec3, $F: Type, shape: F) -> float {
    low: float = 0;
    high: float = 1;

    for 0..80 {
        m1 := low + (high - low) / 3;
        m2 := high - (high - low) / 3;
        if distance_to(shape, point_at(Segment3.{ a, b }, m1)) < distance_to(shape, point_at(Segment3.{ a, b }, m2)) high = m2;
        else low = m1;
    }

    return distance_to(shape, point_at(Segment3.{ a, b }, (low + high) / 2));
}

// The distance between two segments by nested ternary search over both parameters; the distance
// between two points, each moving along a segment, is jointly convex.
nested_segment_distance :: (s: Segment3, t: Segment3) -> float {
    inner :: (s: Segment3, t: Segment3, p: Vec3) -> float {
        low: float = 0;
        high: float = 1;

        for 0..60 {
            m1 := low + (high - low) / 3;
            m2 := high - (high - low) / 3;
            if distance(p, point_at(t, m1)) < distance(p, point_at(t, m2)) high = m2;
            else low = m1;
        }

        return distance(p, point_at(t, (low + high) / 2));
    }

    low: float = 0;
    high: float = 1;

    for 0..60 {
        m1 := low + (high - low) / 3;
        m2 := high - (high - low) / 3;
        if inner(s, t, point_at(s, m1)) < inner(s, t, point_at(s, m2)) high = m2;
        else low = m1;
    }

    return inner(s, t, point_at(s, (low + high) / 2));
}
