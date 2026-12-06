// View volumes from projection matrices.

// The frustum a view-projection matrix sees, for a clip space whose depth runs from 0 to 1
// (`perspective_rh_zo` and the other `_zo` projections of Linear: WebGPU, Vulkan, Metal,
// Direct3D). `view_proj` is `projection * view`, so the frustum is in world space; pass just
// the projection for a frustum in view space. A point is inside when its clip coordinates satisfy
// `-w <= x <= w`, `-w <= y <= w` and `0 <= z <= w`.
//
// Each plane is normalized and faces inward, so [signed_distance] to it is a distance in world
// units. Works for orthographic projections too. A reverse-Z projection works as it is: its `NEAR`
// slot then holds the plane at the far end, and its `FAR` slot the near one, because the planes are
// named by the depth they bound. An infinite far plane is a zero plane that holds every point.
//
// ```jai
// #import "Extensions/Linear";
// view := look_at_rh(Mat4, Vec3.{ 0, 0, 5 }, Vec3.ZERO, Vec3.Y);
// proj := perspective_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1, 10);
// f := frustum_zo(Frustum, proj * view);
// assert(contains(f, Vec3.ZERO) && !contains(f, Vec3.{ 0, 0, 6 }) && !contains(f, Vec3.{ 0, 0, -6 }));
// assert(approx_equal(signed_distance(f.planes[Frustum.NEAR], Vec3.ZERO), 4, 1.0e-5));
// ```
frustum_zo :: ($F: Type, view_proj: Mat(4, F.T)) -> F #modify {
    return shape_kind(F) == .FRUSTUM, tprint("Geometry: frustum_zo builds a Frustum or DFrustum, not %", F);
} {
    r0 := row(view_proj, 0);
    r1 := row(view_proj, 1);
    r2 := row(view_proj, 2);
    r3 := row(view_proj, 3);
    result: F;
    result.planes[F.LEFT] = plane_from_clip_row(r3 + r0);
    result.planes[F.RIGHT] = plane_from_clip_row(r3 - r0);
    result.planes[F.BOTTOM] = plane_from_clip_row(r3 + r1);
    result.planes[F.TOP] = plane_from_clip_row(r3 - r1);
    result.planes[F.NEAR] = plane_from_clip_row(r2);
    result.planes[F.FAR] = plane_from_clip_row(r3 - r2);

    return result;
}

// [frustum_zo] for a clip space whose depth runs from -1 to 1 (`perspective_rh_no` and the other
// `_no` projections of Linear: OpenGL).
//
// ```jai
// #import "Extensions/Linear";
// proj := perspective_rh_no(Mat4, radians(cast(float) 90.0), 1, 1, 10);
// f := frustum_no(Frustum, proj);
// assert(contains(f, Vec3.{ 0, 0, -5 }) && !contains(f, Vec3.{ 0, 0, -11 }) && !contains(f, Vec3.{ 0, 0, -0.5 }));
// ```
frustum_no :: ($F: Type, view_proj: Mat(4, F.T)) -> F #modify {
    return shape_kind(F) == .FRUSTUM, tprint("Geometry: frustum_no builds a Frustum or DFrustum, not %", F);
} {
    r0 := row(view_proj, 0);
    r1 := row(view_proj, 1);
    r2 := row(view_proj, 2);
    r3 := row(view_proj, 3);
    result: F;
    result.planes[F.LEFT] = plane_from_clip_row(r3 + r0);
    result.planes[F.RIGHT] = plane_from_clip_row(r3 - r0);
    result.planes[F.BOTTOM] = plane_from_clip_row(r3 + r1);
    result.planes[F.TOP] = plane_from_clip_row(r3 - r1);
    result.planes[F.NEAR] = plane_from_clip_row(r3 + r2);
    result.planes[F.FAR] = plane_from_clip_row(r3 - r2);

    return result;
}

// The eight corners of the frustum, found as the meeting points of its planes, and whether they
// exist. The first four are the corners on the `NEAR` plane in the order left-bottom, right-bottom,
// right-top, left-top (as seen looking along the frustum), and the last four are the same on the `FAR`
// plane. For a reverse-Z projection the `NEAR` plane is the far end, so the first four are the
// farther ones. With an infinite far plane, or planes that do not meet in a point, `ok` is false and
// the corners are zero.
//
// ```jai
// #import "Extensions/Linear";
// f := frustum_zo(Frustum, perspective_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1, 10));
// corners, ok := frustum_corners(f);
// assert(ok);
// assert(approx_equal(corners[0], Vec3.{ -1, -1, -1 }, 1.0e-5));
// assert(approx_equal(corners[6], Vec3.{ 10, 10, -10 }, 1.0e-4));
// ```
frustum_corners :: (frustum: $F/Frustum_Of) -> [8] Vec(3, F.T), bool {
    corners: [8] Vec(3, F.T);
    sides := int.[F.LEFT, F.RIGHT, F.RIGHT, F.LEFT];
    rows := int.[F.BOTTOM, F.BOTTOM, F.TOP, F.TOP];

    for i: 0..7 {
        depth := ifx i < 4 then F.NEAR else F.FAR;
        p, ok := meet_of_planes(frustum.planes[sides[i % 4]], frustum.planes[rows[i % 4]], frustum.planes[depth]);

        if !ok {
            zero: [8] Vec(3, F.T);
            return zero, false;
        }

        corners[i] = p;
    }

    return corners, true;
}

// The box around a frustum: the box of its [frustum_corners]. A frustum that is not closed (an
// infinite far plane) has no corners, so its box reaches infinity in every direction.
//
// ```jai
// #import "Extensions/Linear";
// f := frustum_no(Frustum, orthographic_rh_no(Mat4, -2, 2, -1, 1, 1, 5));
// box := bounds(f);
// assert(approx_equal(box.min, Vec3.{ -2, -1, -5 }, 1.0e-5) && approx_equal(box.max, Vec3.{ 2, 1, -1 }, 1.0e-5));
// ```
bounds :: (frustum: $F/Frustum_Of) -> Aabb(3, F.T) {
    corners, ok := frustum_corners(frustum);

    if !ok return .{ Vec(3, F.T).{ -infinity(F.T), -infinity(F.T), -infinity(F.T) }, Vec(3, F.T).{ infinity(F.T), infinity(F.T), infinity(F.T) } };

    return bounding_aabb(corners);
}

// The view-projection matrix of an orthographic camera looking along `direction` that just holds
// `box`, with depth 0 to 1 as for [frustum_zo]. A directional light's shadow map is fitted this way:
// the box is whatever the light must cover, and the result maps it onto the whole of clip space,
// touching every side. `up` says which way is up in the image and must not be parallel to
// `direction`. An empty box gives the identity. A box with no depth along `direction` has no
// depth range to map: inflate it first.
//
// ```jai
// #import "Extensions/Linear";
// box := Aabb3.{ min = Vec3.{ -4, 0, -4 }, max = Vec3.{ 4, 2, 4 } };
// light := fit_orthographic_zo(box, Vec3.{ 0, -1, 0 }, Vec3.Z);
// // Every corner of the box lands inside clip space.
// for k: 0..7 {
//     p := project_point(light, corner(box, k));
//     assert(p.x >= -1.0001 && p.x <= 1.0001 && p.y >= -1.0001 && p.y <= 1.0001 && p.z >= -0.0001 && p.z <= 1.0001);
// }
// ```
fit_orthographic_zo :: (box: Aabb(3, $T), direction: Vec(3, T), up: Vec(3, T)) -> Mat(4, T) {
    if is_empty(box) return Mat(4, T).IDENTITY;

    view := look_to_rh(Mat(4, T), center(box), direction, up);
    local := light_space_bounds(view, box);

    return orthographic_rh_zo(Mat(4, T), local.min.x, local.max.x, local.min.y, local.max.y, -local.max.z, -local.min.z) * view;
}

// [fit_orthographic_zo] for depth -1 to 1, as for [frustum_no].
//
// ```jai
// #import "Extensions/Linear";
// box := Aabb3.{ min = Vec3.NEG_ONE, max = Vec3.ONE };
// light := fit_orthographic_no(box, Vec3.NEG_Y, Vec3.Z);
// assert(approx_equal(project_point(light, Vec3.ZERO), Vec3.ZERO, 1.0e-5));
// ```
fit_orthographic_no :: (box: Aabb(3, $T), direction: Vec(3, T), up: Vec(3, T)) -> Mat(4, T) {
    if is_empty(box) return Mat(4, T).IDENTITY;

    view := look_to_rh(Mat(4, T), center(box), direction, up);
    local := light_space_bounds(view, box);

    return orthographic_rh_no(Mat(4, T), local.min.x, local.max.x, local.min.y, local.max.y, -local.max.z, -local.min.z) * view;
}

// The frustum of an orthographic camera looking along `direction` that just holds `box`: the six
// planes of [fit_orthographic_zo], which are the same in either depth convention. Every point of the
// box is inside, and each plane touches it. Use it to cull what a light can see, or to find which
// objects can cast a shadow into the box.
//
// ```jai
// #import "Extensions/Linear";
// box := Aabb3.{ min = Vec3.{ -4, 0, -4 }, max = Vec3.{ 4, 2, 4 } };
// light := fit_frustum(Frustum, box, Vec3.{ 1, -1, 0 }, Vec3.Z);
// assert(classify(light, box) != .OUTSIDE && contains(light, center(box)));
// assert(!contains(light, Vec3.{ 0, 30, 0 }));
// ```
fit_frustum :: ($F: Type, box: Aabb(3, F.T), direction: Vec(3, F.T), up: Vec(3, F.T)) -> F #modify {
    return shape_kind(F) == .FRUSTUM, tprint("Geometry: fit_frustum builds a Frustum or DFrustum, not %", F);
} {
    return frustum_zo(F, fit_orthographic_zo(box, direction, up));
}

#scope_module

// The plane `row.x * x + row.y * y + row.z * z + row.w >= 0`, normalized when its normal is not
// zero.
plane_from_clip_row :: (row: Vec(4, $T)) -> Plane(3, T) {
    n := Vec(3, T).{ row.x, row.y, row.z };
    d := row.w;
    size := length(n);

    if size > 0 {
        n = n / size;
        d = d / size;
    }

    return .{ n, -d };
}

// The box of `box` after the view transform.
light_space_bounds :: (view: Mat(4, $T), box: Aabb(3, T)) -> Aabb(3, T) {
    local: Aabb(3, T);

    for k: 0..7 local = merge(local, transform_point(view, corner(box, k)));

    return local;
}

// The point where three planes meet, and false when they do not meet in exactly one point.
meet_of_planes :: (a: Plane(3, $T), b: Plane(3, T), c: Plane(3, T)) -> Vec(3, T), bool {
    bc := cross(b.normal, c.normal);
    determinant := dot(a.normal, bc);

    if determinant == 0 return .{}, false;

    p := (bc * a.offset + cross(c.normal, a.normal) * b.offset + cross(a.normal, b.normal) * c.offset) / determinant;

    return p, true;
}
