// Constructors and small queries for planes, rays, segments and triangles.

// ---- Boxes ----

// The box around `center` that reaches `half` along each axis. Negative `half` gives an empty box.
//
// ```jai
// #import "Extensions/Linear";
// box := from_center_half_extents(Aabb3, Vec3.{ 1, 1, 1 }, Vec3.{ 1, 2, 3 });
// assert(box.min == Vec3.{ 0, -1, -2 } && box.max == Vec3.{ 2, 3, 4 });
// ```
from_center_half_extents :: ($A: Type, center: Vec(A.N, A.T), half: Vec(A.N, A.T)) -> A #modify {
    return shape_kind(A) == .AABB, tprint("Geometry: from_center_half_extents builds an Aabb, not %", A);
} {
    return .{ center - half, center + half };
}

// ---- Planes and lines ----

// The plane through `point` facing along `normal`, which is normalized for you (a zero normal gives
// a zero plane, which holds every point at distance 0). In 2D it is a line.
//
// ```jai
// #import "Extensions/Linear";
// p := from_point_normal(Plane3, Vec3.{ 0, 2, 0 }, Vec3.{ 0, 5, 0 });
// assert(p.normal == Vec3.Y && p.offset == 2);
// ```
from_point_normal :: ($P: Type, point: Vec(P.N, P.T), normal: Vec(P.N, P.T)) -> P #modify {
    return shape_kind(P) == .PLANE, tprint("Geometry: from_point_normal builds a Plane, not %", P);
} {
    n := normalize_or_zero(normal);
    return .{ n, dot(n, point) };
}

// The plane through three points. It faces the side from which `a`, `b`, `c` run counterclockwise.
// Collinear points give a zero plane.
//
// ```jai
// #import "Extensions/Linear";
// p := plane_through(Plane3, Vec3.ZERO, Vec3.X, Vec3.Y);
// assert(p.normal == Vec3.Z && p.offset == 0);
// ```
plane_through :: ($P: Type, a: Vec(3, P.T), b: Vec(3, P.T), c: Vec(3, P.T)) -> P #modify {
    return shape_kind(P) == .PLANE && shape_dimension(P) == 3, tprint("Geometry: plane_through builds a Plane3, not %", P);
} {
    n := normalize_or_zero(cross(b - a, c - a));
    return .{ n, dot(n, a) };
}

// The line through two points, as a 2D plane. It faces to the left of the direction from `a` to
// `b`. Equal points give a zero line.
//
// ```jai
// #import "Extensions/Linear";
// l := line_through(Line2, Vec2.ZERO, Vec2.X);
// assert(l.normal == Vec2.Y && signed_distance(l, Vec2.{ 7, 3 }) == 3);
// ```
line_through :: ($P: Type, a: Vec(2, P.T), b: Vec(2, P.T)) -> P #modify {
    return shape_kind(P) == .PLANE && shape_dimension(P) == 2, tprint("Geometry: line_through builds a Line2, not %", P);
} {
    n := normalize_or_zero(perp(b - a));
    return .{ n, dot(n, a) };
}

// How far `p` is from the plane, positive on the side the normal points to and negative behind it.
// It is a distance in length units when the normal is a unit vector.
//
// ```jai
// #import "Extensions/Linear";
// ground := from_point_normal(Plane3, Vec3.{ 0, 1, 0 }, Vec3.Y);
// assert(signed_distance(ground, Vec3.{ 4, 3, 0 }) == 2 && signed_distance(ground, Vec3.ZERO) == -1);
// ```
signed_distance :: (plane: $P/Plane, p: Vec(P.N, P.T)) -> P.T {
    return dot(plane.normal, p) - plane.offset;
}

// The plane facing the other way.
//
// ```jai
// #import "Extensions/Linear";
// p := from_point_normal(Plane3, Vec3.{ 0, 1, 0 }, Vec3.Y);
// assert(flip(p).normal == Vec3.NEG_Y && signed_distance(flip(p), Vec3.ZERO) == 1);
// ```
flip :: (plane: $P/Plane) -> P {
    return .{ -plane.normal, -plane.offset };
}

// ---- Rays and segments ----

// The point `origin + direction * t` of the ray.
//
// ```jai
// #import "Extensions/Linear";
// r := Ray3.{ origin = Vec3.ZERO, direction = Vec3.{ 0, 2, 0 } };
// assert(point_at(r, 1.5) == Vec3.{ 0, 3, 0 });
// ```
point_at :: (ray: $R/Ray, t: R.T) -> Vec(R.N, R.T) {
    return ray.origin + ray.direction * t;
}

// The point `a + (b - a) * t` of the segment: `a` at 0 and `b` at 1.
//
// ```jai
// #import "Extensions/Linear";
// s := Segment3.{ a = Vec3.ZERO, b = Vec3.{ 4, 0, 0 } };
// assert(point_at(s, 0.25) == Vec3.X);
// ```
point_at :: (segment: $S/Segment, t: S.T) -> Vec(S.N, S.T) {
    return segment.a + (segment.b - segment.a) * t;
}

// The ray from `origin` toward `target`, with a unit direction. Equal points give a zero
// direction.
//
// ```jai
// #import "Extensions/Linear";
// r := ray_through(Ray3, Vec3.{ 0, 0, 5 }, Vec3.ZERO);
// assert(r.origin == Vec3.{ 0, 0, 5 } && r.direction == Vec3.NEG_Z);
// ```
ray_through :: ($R: Type, origin: Vec(R.N, R.T), target: Vec(R.N, R.T)) -> R #modify {
    return shape_kind(R) == .RAY, tprint("Geometry: ray_through builds a Ray, not %", R);
} {
    return .{ origin, normalize_or_zero(target - origin) };
}

// The ray a screen point picks: the line through the camera that lands on `ndc`, a point in
// normalized device coordinates (`x` and `y` in -1 to 1, y up) after `view_proj`.
// `inverse_view_proj` is the inverse of the matrix `projection * view`. The ray starts at the
// point of the near depth `near_depth` and runs toward the far depth `far_depth` (the depths the
// projection gives its near and far planes: 0 and 1 for `_zo`, -1 and 1 for `_no`). `direction` is a
// unit vector. Use [ray_from_ndc_zo] and [ray_from_ndc_no] to skip the depths; for a reverse-Z
// projection pass 1 and 0.01 (or any depth other than 0, which is infinitely far).
//
// ```jai
// #import "Extensions/Linear";
// view := look_at_rh(Mat4, Vec3.{ 0, 0, 5 }, Vec3.ZERO, Vec3.Y);
// proj := perspective_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1, 100);
// inv, ok := inverse(proj * view);
// r := ray_from_ndc(inv, Vec2.ZERO, 0, 1);
// assert(ok && approx_equal(r.origin, Vec3.{ 0, 0, 4 }, 1.0e-4) && approx_equal(r.direction, Vec3.NEG_Z, 1.0e-5));
// ```
ray_from_ndc :: (inverse_view_proj: Mat(4, $T), ndc: Vec(2, T), near_depth: T, far_depth: T) -> Ray(3, T) {
    near_point := project_point(inverse_view_proj, Vec(3, T).{ ndc.x, ndc.y, near_depth });
    far_point := project_point(inverse_view_proj, Vec(3, T).{ ndc.x, ndc.y, far_depth });
    return .{ near_point, normalize_or_zero(far_point - near_point) };
}

// [ray_from_ndc] for a projection with depth 0 to 1 (`perspective_rh_zo` and the other `_zo`
// forms), which WebGPU, Vulkan, Metal and Direct3D use.
//
// ```jai
// #import "Extensions/Linear";
// view := look_at_rh(Mat4, Vec3.{ 0, 0, 5 }, Vec3.ZERO, Vec3.Y);
// proj := perspective_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1, 100);
// inv, ok := inverse(proj * view);
// r := ray_from_ndc_zo(inv, Vec2.{ 1, 0 });
// assert(ok && approx_equal(r.direction, normalize(Vec3.{ 1, 0, -1 }), 1.0e-5));
// ```
ray_from_ndc_zo :: (inverse_view_proj: Mat(4, $T), ndc: Vec(2, T)) -> Ray(3, T) {
    return ray_from_ndc(inverse_view_proj, ndc, 0, 1);
}

// [ray_from_ndc] for a projection with depth -1 to 1 (`perspective_rh_no` and the other `_no`
// forms), which OpenGL uses.
//
// ```jai
// #import "Extensions/Linear";
// view := look_at_rh(Mat4, Vec3.{ 0, 0, 5 }, Vec3.ZERO, Vec3.Y);
// proj := perspective_rh_no(Mat4, radians(cast(float) 90.0), 1, 1, 100);
// inv, ok := inverse(proj * view);
// r := ray_from_ndc_no(inv, Vec2.ZERO);
// assert(ok && approx_equal(r.origin, Vec3.{ 0, 0, 4 }, 1.0e-4));
// ```
ray_from_ndc_no :: (inverse_view_proj: Mat(4, $T), ndc: Vec(2, T)) -> Ray(3, T) {
    return ray_from_ndc(inverse_view_proj, ndc, -1, 1);
}

// ---- Triangles ----

// The unit normal of a 3D triangle by the right-hand rule on `a, b, c`. A degenerate triangle
// gives a zero vector.
//
// ```jai
// #import "Extensions/Linear";
// t := Triangle3.{ a = Vec3.ZERO, b = Vec3.X, c = Vec3.Y };
// assert(normal(t) == Vec3.Z);
// assert(normal(Triangle3.{ a = t.a, b = t.b, c = t.b }) == Vec3.ZERO);
// ```
normal :: (triangle: $S/Triangle) -> Vec(S.N, S.T) #modify {
    return shape_dimension(S) == 3, "Geometry: only a 3D triangle has a normal";
} {
    return normalize_or_zero(cross(triangle.b - triangle.a, triangle.c - triangle.a));
}

// The area of the triangle.
//
// ```jai
// #import "Extensions/Linear";
// assert(area(Triangle2.{ a = Vec2.ZERO, b = Vec2.{ 4, 0 }, c = Vec2.{ 0, 3 } }) == 6);
// assert(area(Triangle3.{ a = Vec3.ZERO, b = Vec3.X, c = Vec3.Y }) == 0.5);
// ```
area :: (triangle: $S/Triangle) -> S.T {
    ab := triangle.b - triangle.a;
    ac := triangle.c - triangle.a;

    #if S.N == 3 {
        return length(cross(ab, ac)) * cast(S.T) 0.5;
    } else {
        return sabs(perp_dot(ab, ac)) * cast(S.T) 0.5;
    }
}

// The weights `(u, v, w)` with `p = a*u + b*v + c*w` and `u + v + w = 1`, for the point of the
// triangle nearest to `p` in its plane: the corners get weights 1 and 0 at the corners, and all
// weights are at least 0 exactly when `p` projects inside the triangle (edges included). A degenerate
// triangle (zero area) has no weights: the result is zero and `ok` is false.
//
// ```jai
// #import "Extensions/Linear";
// t := Triangle2.{ a = Vec2.ZERO, b = Vec2.{ 4, 0 }, c = Vec2.{ 0, 4 } };
// w, ok := barycentric(t, Vec2.{ 1, 1 });
// assert(ok && w == Vec3.{ 0.5, 0.25, 0.25 });
// _, ok2 := barycentric(Triangle2.{ a = Vec2.ZERO, b = Vec2.X, c = Vec2.{ 2, 0 } }, Vec2.ZERO);
// assert(!ok2);
// ```
barycentric :: (triangle: $S/Triangle, p: Vec(S.N, S.T)) -> Vec(3, S.T), bool {
    v0 := triangle.b - triangle.a;
    v1 := triangle.c - triangle.a;
    v2 := p - triangle.a;

    // Ratios of areas measured with cross products. Building them from dot products instead
    // subtracts nearly equal numbers for a long thin triangle and loses most of the digits.
    v, w: S.T;

    #if S.N == 3 {
        n := cross(v0, v1);
        denominator := dot(n, n);

        if denominator == 0 return .{}, false;

        v = dot(cross(v2, v1), n) / denominator;
        w = dot(cross(v0, v2), n) / denominator;
    } else {
        denominator := perp_dot(v0, v1);

        if denominator == 0 return .{}, false;

        v = perp_dot(v2, v1) / denominator;
        w = perp_dot(v0, v2) / denominator;
    }

    return .{ 1 - v - w, v, w }, true;
}

// The point with the barycentric weights `w`: `a*w.x + b*w.y + c*w.z`.
//
// ```jai
// #import "Extensions/Linear";
// t := Triangle3.{ a = Vec3.ZERO, b = Vec3.{ 4, 0, 0 }, c = Vec3.{ 0, 4, 0 } };
// assert(from_barycentric(t, Vec3.{ 0.5, 0.25, 0.25 }) == Vec3.{ 1, 1, 0 });
// ```
from_barycentric :: (triangle: $S/Triangle, w: Vec(3, S.T)) -> Vec(S.N, S.T) {
    return triangle.a * w.x + triangle.b * w.y + triangle.c * w.z;
}
