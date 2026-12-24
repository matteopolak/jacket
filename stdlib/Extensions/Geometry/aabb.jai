// Axis-aligned boxes: measures, merging, transforming, and bounding volumes of shapes and point sets.

// ---- Measures ----

// Whether the box contains no point: some axis has `min > max`. A new `Aabb` is empty.
//
// ```jai
// #import "Extensions/Linear";
// assert(is_empty(Aabb3.EMPTY));
// assert(!is_empty(Aabb3.{ min = Vec3.ZERO, max = Vec3.ZERO }));
// ```
is_empty :: (box: $A/Aabb) -> bool {
    for i: 0..A.N - 1 {
        if box.min.e[i] > box.max.e[i] return true;
    }

    return false;
}

// The middle of the box. The empty box has no middle: the result is zero.
//
// ```jai
// #import "Extensions/Linear";
// box := Aabb3.{ min = Vec3.{ 0, 2, 4 }, max = Vec3.{ 2, 4, 8 } };
// assert(center(box) == Vec3.{ 1, 3, 6 });
// ```
center :: (box: $A/Aabb) -> Vec(A.N, A.T) {
    if is_empty(box) return .{};
    return (box.min + box.max) * cast(A.T) 0.5;
}

// The width, height and depth of the box. Zero for an empty box.
//
// ```jai
// #import "Extensions/Linear";
// box := Aabb3.{ min = Vec3.{ 0, 2, 4 }, max = Vec3.{ 2, 4, 8 } };
// assert(size(box) == Vec3.{ 2, 2, 4 });
// ```
size :: (box: $A/Aabb) -> Vec(A.N, A.T) {
    if is_empty(box) return .{};
    return box.max - box.min;
}

// Half of [size]: how far the box reaches from its [center] along each axis.
//
// ```jai
// #import "Extensions/Linear";
// box := Aabb3.{ min = Vec3.{ 0, 2, 4 }, max = Vec3.{ 2, 4, 8 } };
// assert(half_extents(box) == Vec3.{ 1, 1, 2 });
// ```
half_extents :: (box: $A/Aabb) -> Vec(A.N, A.T) {
    return size(box) * cast(A.T) 0.5;
}

// The volume of a 3D box and the area of a 2D one. Zero for an empty box.
//
// ```jai
// #import "Extensions/Linear";
// assert(volume(Aabb3.{ min = Vec3.ZERO, max = Vec3.{ 2, 3, 4 } }) == 24);
// assert(volume(Aabb2.{ min = Vec2.ZERO, max = Vec2.{ 2, 3 } }) == 6);
// ```
volume :: (box: $A/Aabb) -> A.T {
    s := size(box);
    result: A.T = 1;
    for i: 0..A.N - 1 result *= s.e[i];
    return result;
}

// The area of the six faces of a 3D box and the perimeter of a 2D one: the quantity the surface
// area heuristic of an `Extensions/Spatial` `Bvh` build minimizes. Zero for an empty box.
//
// ```jai
// #import "Extensions/Linear";
// assert(surface_area(Aabb3.{ min = Vec3.ZERO, max = Vec3.{ 1, 2, 3 } }) == 22);
// assert(surface_area(Aabb2.{ min = Vec2.ZERO, max = Vec2.{ 1, 2 } }) == 6);
// ```
surface_area :: (box: $A/Aabb) -> A.T {
    s := size(box);

    #if A.N == 3 {
        return 2 * (s.x * s.y + s.y * s.z + s.z * s.x);
    } else {
        return 2 * (s.x + s.y);
    }
}

// The index (0 for x, 1 for y, 2 for z) of the axis along which the box is longest; the lowest
// index on a tie.
//
// ```jai
// #import "Extensions/Linear";
// assert(longest_axis(Aabb3.{ min = Vec3.ZERO, max = Vec3.{ 1, 5, 2 } }) == 1);
// ```
longest_axis :: (box: $A/Aabb) -> int {
    s := size(box);
    best := 0;

    for i: 1..A.N - 1 {
        if s.e[i] > s.e[best] best = i;
    }

    return best;
}

// The corner whose bit `i` of `index` is set for the high side on axis `i`: corner 0 is `min`, the
// last corner (7 in 3D, 3 in 2D) is `max`.
//
// ```jai
// #import "Extensions/Linear";
// box := Aabb3.{ min = Vec3.ZERO, max = Vec3.{ 1, 2, 3 } };
// assert(corner(box, 0) == box.min && corner(box, 7) == box.max && corner(box, 2) == Vec3.{ 0, 2, 0 });
// ```
corner :: (box: $A/Aabb, index: int) -> Vec(A.N, A.T) {
    result: Vec(A.N, A.T);

    for i: 0..A.N - 1 {
        result.e[i] = ifx (index >> i) & 1 then box.max.e[i] else box.min.e[i];
    }

    return result;
}

// ---- Combining ----

// The smallest box that holds both boxes. An empty box adds nothing.
//
// ```jai
// #import "Extensions/Linear";
// a := Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE };
// b := Aabb3.{ min = Vec3.{ 2, 2, 2 }, max = Vec3.{ 3, 3, 3 } };
// assert(merge(a, b) == Aabb3.{ min = Vec3.ZERO, max = Vec3.{ 3, 3, 3 } });
// assert(merge(a, Aabb3.EMPTY) == a);
// ```
merge :: (a: $A/Aabb, b: A) -> A {
    return .{ min(a.min, b.min), max(a.max, b.max) };
}

// The smallest box that holds the box and the point.
//
// ```jai
// #import "Extensions/Linear";
// a := Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE };
// assert(merge(a, Vec3.{ 3, 0.5, -1 }) == Aabb3.{ min = Vec3.{ 0, 0, -1 }, max = Vec3.{ 3, 1, 1 } });
// ```
merge :: (a: $A/Aabb, p: Vec(A.N, A.T)) -> A {
    return .{ min(a.min, p), max(a.max, p) };
}

// The box that grows by `margin` on every side (it shrinks when `margin` is negative, and is empty
// once it shrinks past nothing). An empty box stays empty.
//
// ```jai
// #import "Extensions/Linear";
// a := Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE };
// assert(inflate(a, 0.5) == Aabb3.{ min = Vec3.{ -0.5, -0.5, -0.5 }, max = Vec3.{ 1.5, 1.5, 1.5 } });
// assert(is_empty(inflate(a, -0.75)));
// ```
inflate :: (box: $A/Aabb, margin: A.T) -> A {
    if is_empty(box) return box;
    return .{ box.min - margin, box.max + margin };
}

// The box both boxes share. Disjoint boxes give an empty box; touching ones give a flat box.
//
// ```jai
// #import "Extensions/Linear";
// a := Aabb3.{ min = Vec3.ZERO, max = Vec3.{ 2, 2, 2 } };
// b := Aabb3.{ min = Vec3.ONE, max = Vec3.{ 3, 3, 3 } };
// assert(intersection(a, b) == Aabb3.{ min = Vec3.ONE, max = Vec3.{ 2, 2, 2 } });
// assert(is_empty(intersection(a, Aabb3.{ min = Vec3.{ 5, 5, 5 }, max = Vec3.{ 6, 6, 6 } })));
// ```
intersection :: (a: $A/Aabb, b: A) -> A {
    return .{ max(a.min, b.min), min(a.max, b.max) };
}

// Whether the box `inner` lies wholly inside `outer`, touching allowed. An empty `inner` is inside
// every box.
//
// ```jai
// #import "Extensions/Linear";
// outer := Aabb3.{ min = Vec3.ZERO, max = Vec3.{ 4, 4, 4 } };
// assert(contains(outer, Aabb3.{ min = Vec3.ONE, max = Vec3.{ 4, 2, 2 } }));
// assert(!contains(outer, Aabb3.{ min = Vec3.ONE, max = Vec3.{ 5, 2, 2 } }));
// ```
contains :: (outer: $A/Aabb, inner: A) -> bool {
    return all(less_eq(outer.min, inner.min)) && all(greater_eq(outer.max, inner.max));
}

// ---- Bounds of other things ----

// An oriented box with the same shape as the axis-aligned box, so it can be transformed.
//
// ```jai
// #import "Extensions/Linear";
// o := to_obb(Aabb3.{ min = Vec3.ZERO, max = Vec3.{ 2, 4, 6 } });
// assert(o.center == Vec3.{ 1, 2, 3 } && o.half_extents == Vec3.{ 1, 2, 3 } && o.axes == Mat3.IDENTITY);
// ```
to_obb :: (box: $A/Aabb) -> Obb(A.N, A.T) {
    return .{ center = center(box), half_extents = half_extents(box) };
}

// The smallest axis-aligned box around a shape. A ray has no bounds, and neither does a plane or
// a frustum.
//
// ```jai
// #import "Extensions/Linear";
// s := Sphere3.{ center = Vec3.{ 1, 2, 3 }, radius = 1 };
// assert(bounds(s) == Aabb3.{ min = Vec3.{ 0, 1, 2 }, max = Vec3.{ 2, 3, 4 } });
// t := Triangle3.{ a = Vec3.ZERO, b = Vec3.{ 2, 0, 0 }, c = Vec3.{ 0, 3, 1 } };
// assert(bounds(t) == Aabb3.{ min = Vec3.ZERO, max = Vec3.{ 2, 3, 1 } });
// ```
bounds :: (shape: $S/Sphere) -> Aabb(S.N, S.T) {
    return .{ shape.center - shape.radius, shape.center + shape.radius };
}

// The box of an oriented box.
//
// ```jai
// #import "Extensions/Linear";
// o := Obb2.{ center = Vec2.ZERO, half_extents = Vec2.{ 2, 1 }, axes = rotation(Mat2, radians(cast(float) 90.0)) };
// assert(approx_equal(bounds(o).max, Vec2.{ 1, 2 }, 1.0e-6));
// ```
bounds :: (shape: $S/Obb) -> Aabb(S.N, S.T) {
    reach: Vec(S.N, S.T);

    for i: 0..S.N - 1 {
        for j: 0..S.N - 1 {
            reach.e[i] += sabs(shape.axes.cols[j].e[i]) * shape.half_extents.e[j];
        }
    }

    return .{ shape.center - reach, shape.center + reach };
}

// The box of a capsule: its segment's box grown by the radius.
//
// ```jai
// #import "Extensions/Linear";
// c := Capsule3.{ a = Vec3.ZERO, b = Vec3.{ 0, 2, 0 }, radius = 0.5 };
// assert(bounds(c) == Aabb3.{ min = Vec3.{ -0.5, -0.5, -0.5 }, max = Vec3.{ 0.5, 2.5, 0.5 } });
// ```
bounds :: (shape: $S/Capsule) -> Aabb(S.N, S.T) {
    return .{ min(shape.a, shape.b) - shape.radius, max(shape.a, shape.b) + shape.radius };
}

// The box of a segment.
//
// ```jai
// #import "Extensions/Linear";
// s := Segment2.{ a = Vec2.{ 3, 0 }, b = Vec2.{ 1, 4 } };
// assert(bounds(s) == Aabb2.{ min = Vec2.{ 1, 0 }, max = Vec2.{ 3, 4 } });
// ```
bounds :: (shape: $S/Segment) -> Aabb(S.N, S.T) {
    return .{ min(shape.a, shape.b), max(shape.a, shape.b) };
}

// The box of a triangle.
//
// ```jai
// #import "Extensions/Linear";
// t := Triangle2.{ a = Vec2.ZERO, b = Vec2.{ 2, 0 }, c = Vec2.{ 0, 3 } };
// assert(bounds(t) == Aabb2.{ min = Vec2.ZERO, max = Vec2.{ 2, 3 } });
// ```
bounds :: (shape: $S/Triangle) -> Aabb(S.N, S.T) {
    return .{ min(min(shape.a, shape.b), shape.c), max(max(shape.a, shape.b), shape.c) };
}

// A box is its own bounds.
//
// ```jai
// #import "Extensions/Linear";
// box := Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE };
// assert(bounds(box) == box);
// ```
bounds :: (shape: $S/Aabb) -> S {
    return shape;
}

// The smallest axis-aligned box around the points. No points give the empty box.
//
// ```jai
// #import "Extensions/Linear";
// points := Vec3.[.{ 1, 5, 0 }, .{ -2, 1, 3 }, .{ 0, 0, -4 }];
// assert(bounding_aabb(points) == Aabb3.{ min = Vec3.{ -2, 0, -4 }, max = Vec3.{ 1, 5, 3 } });
// ```
bounding_aabb :: (points: [] Vec($N, $T)) -> Aabb(N, T) {
    result: Aabb(N, T);
    for points result = merge(result, it);
    return result;
}

// A sphere around the points, by Ritter's method: start from the two farthest of a few probe points,
// then grow to take in every point left outside. It is not the smallest sphere, but is usually within
// about 5 percent in radius, and every point is inside it (up to rounding). No points give a sphere
// of radius 0 at the origin.
//
// ```jai
// #import "Extensions/Linear";
// points := Vec3.[.{ 1, 0, 0 }, .{ -1, 0, 0 }, .{ 0, 1, 0 }, .{ 0, 0, 1 }];
// s := bounding_sphere(points);
// for points assert(distance(s.center, it) <= s.radius * 1.0001);
// ```
bounding_sphere :: (points: [] Vec($N, $T)) -> Sphere(N, T) {
    result: Sphere(N, T);
    if points.count == 0 return result;

    farthest :: (points: [] Vec(N, T), from: Vec(N, T)) -> Vec(N, T) {
        best := points[0];
        best_distance := distance_squared(from, best);

        for points {
            d := distance_squared(from, it);

            if d > best_distance {
                best = it;
                best_distance = d;
            }
        }

        return best;
    }

    p := farthest(points, points[0]);
    q := farthest(points, p);

    result.center = (p + q) * cast(T) 0.5;
    result.radius = distance(p, q) * cast(T) 0.5;

    for 0..1 {
        for points {
            d := distance(result.center, it);

            if d > result.radius {
                grown := (result.radius + d) * cast(T) 0.5;
                result.center += (it - result.center) * ((grown - result.radius) / d);
                result.radius = grown;
            }
        }
    }

    return result;
}

// ---- Transforming ----

// The smallest axis-aligned box around the box after `m` moves, turns and scales it. `m` is a
// `Mat4` or `Affine3` for a 3D box, a `Mat3` or `Affine2` for a 2D one (or their `float64`
// forms); a projection row is ignored. An empty box stays empty. The result is exact for the
// transformed corners (Arvo's method) but is larger than the turned box when `m` rotates.
//
// ```jai
// #import "Extensions/Linear";
// box := Aabb3.{ min = Vec3.{ -1, -1, -1 }, max = Vec3.ONE };
// moved := transform(box, translation(Mat4, Vec3.{ 10, 0, 0 }));
// assert(moved == Aabb3.{ min = Vec3.{ 9, -1, -1 }, max = Vec3.{ 11, 1, 1 } });
// quarter := transform(box, rotation_z(Affine3, radians(cast(float) 90.0)));
// assert(approx_equal(quarter.max, Vec3.ONE, 1.0e-6));
// ```
transform :: (box: $A/Aabb, m: $M) -> A #modify {
    return placement_fits(A, M, "transform");
} {
    result: A;
    if is_empty(box) return result;

    for i: 0..A.N - 1 {
        low := placement_origin(m, i);
        high := low;

        for j: 0..A.N - 1 {
            e := placement_entry(m, i, j);
            u := e * box.min.e[j];
            v := e * box.max.e[j];

            low += smin(u, v);
            high += smax(u, v);
        }

        result.min.e[i] = low;
        result.max.e[i] = high;
    }

    return result;
}

// The sphere after `m` moves it. A sphere stays a sphere only under a uniform scale, which scales
// the radius exactly; under a non-uniform scale or a shear the result is a sphere around the moved
// one. Its radius is the smallest possible when `m` scales before or after it rotates, and may be
// somewhat larger under a shear. `m` is as for [transform].
//
// ```jai
// #import "Extensions/Linear";
// s := Sphere3.{ center = Vec3.X, radius = 1 };
// m := translation(Mat4, Vec3.{ 0, 5, 0 }) * scale(Mat4, Vec3.{ 2, 2, 2 });
// moved := transform(s, m);
// assert(moved.center == Vec3.{ 2, 5, 0 } && moved.radius == 2);
// ```
transform :: (sphere: $S/Sphere, m: $M) -> S #modify {
    return placement_fits(S, M, "transform");
} {
    result: S;
    result.center = transform_point(m, sphere.center);

    // The square of the largest stretch of `m` is at most the largest sum of magnitudes along a
    // line of `M^T M`, and likewise of `M M^T`. The first is exact when `m` scales
    // and then rotates, the second when it rotates and then scales.
    by_columns: S.T = 0;
    by_rows: S.T = 0;

    for j: 0..S.N - 1 {
        column_sum: S.T = 0;
        row_sum: S.T = 0;

        for k: 0..S.N - 1 {
            column_dot: S.T = 0;
            row_dot: S.T = 0;

            for i: 0..S.N - 1 {
                column_dot += placement_entry(m, i, j) * placement_entry(m, i, k);
                row_dot += placement_entry(m, j, i) * placement_entry(m, k, i);
            }

            column_sum += sabs(column_dot);
            row_sum += sabs(row_dot);
        }

        by_columns = smax(by_columns, column_sum);
        by_rows = smax(by_rows, row_sum);
    }

    result.radius = sphere.radius * root(smin(by_columns, by_rows));

    return result;
}

#scope_module

// The part of a `Mat` or `Affine` a transform takes.
placement_size :: (M: Type) -> int {
    info := cast(*Type_Info) M;
    if info.type != .STRUCT return 0;

    source := (cast(*Type_Info_Struct) info).polymorph_source_struct;

    if source == type_info(Affine) {
        for struct_members(M) {
            if it.name == "origin" return lane_count(cast(Type) it.type);
        }
    }

    if source == type_info(Mat) {
        for struct_members(M) {
            if it.name == "cols" return (cast(*Type_Info_Array) it.type).array_count - 1;
        }
    }

    return 0;
}

placement_element :: (M: Type) -> Type {
    for struct_members(M) {
        if it.name == "cols" return element_of(cast(Type) (cast(*Type_Info_Array) it.type).element_type);
        if it.name == "origin" return element_of(cast(Type) it.type);
    }

    return void;
}

placement_fits :: (S: Type, M: Type, what: string) -> bool, string {
    size := placement_size(M);

    if size != shape_dimension(S) || placement_element(M) != shape_element(S) {
        return false, tprint("Geometry: % of a % takes a Mat or Affine of the same size and float type (a Mat4 or Affine3 for 3D), not %", what, S, M);
    }

    return true, "";
}

is_affine_type :: (M: Type) -> bool {
    info := cast(*Type_Info) M;
    return info.type == .STRUCT && (cast(*Type_Info_Struct) info).polymorph_source_struct == type_info(Affine);
}

// Row `i`, column `j` of the linear part.
placement_entry :: inline (m: $M, i: int, j: int) -> M.T {
    #if is_affine_type(M) {
        return m.basis.cols[j].e[i];
    } else {
        return m.cols[j].e[i];
    }
}

// Element `i` of the translation.
placement_origin :: inline (m: $M, i: int) -> M.T {
    #if is_affine_type(M) {
        return m.origin.e[i];
    } else {
        return m.cols[M.N - 1].e[i];
    }
}
