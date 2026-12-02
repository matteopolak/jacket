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
// proj := perspective_rh_zo(Mat4, radians(90.0), 1, 1, 10);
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
// proj := perspective_rh_no(Mat4, radians(90.0), 1, 1, 10);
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
