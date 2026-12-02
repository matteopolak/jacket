// View and projection matrices.
//
// Suffixes say the conventions, so a call never guesses:
// - `_rh` is right-handed: the camera looks down -Z, +Y up, +X right (glTF, OpenGL, Vulkan with a
//   Y flip, most engines). `_lh` is left-handed: the camera looks down +Z (Direct3D's classic
//   convention, Unity).
// - `_zo` maps depth to 0..1 (WebGPU, Vulkan, Metal, Direct3D). `_no` maps it to -1..1 (OpenGL).
//
// Clip-space Y points up in every function; Vulkan's Y points down, so flip `cols[1].y` or the
// viewport there.

// The view matrix of a right-handed camera at `eye` looking at `target`, with `up` roughly up:
// it moves the world so the camera sits at the origin looking down -Z. A `Mat3` or `Quat` gives only
// the rotation of that view, which is how a camera or a turret aims.
//
// ```jai
// view := look_at_rh(Mat4, Vec3.{ 0, 0, 5 }, Vec3.ZERO, Vec3.Y);
// assert(approx_equal(transform_point(view, Vec3.ZERO), Vec3.{ 0, 0, -5 }, 1.0e-6));
//
// turn := look_at_rh(Quat, Vec3.{ 5, 0, 0 }, Vec3.ZERO, Vec3.Y);
// assert(approx_equal(turn * Vec3.NEG_X, Vec3.NEG_Z, 1.0e-6));
// ```
look_at_rh :: inline ($M: Type, eye: Vec(3, M.T), target: Vec(3, M.T), up: Vec(3, M.T)) -> M #modify {
    return is_view_target(M, "look_at_rh");
} {
    #if is_rotation_view(M) {
        return look_to_rh(M, target - eye, up);
    } else {
        return look_to_rh(M, eye, target - eye, up);
    }
}

// The view matrix of a left-handed camera at `eye` looking at `target`: the camera looks down +Z.
// A `Mat3` or `Quat` gives only the rotation.
//
// ```jai
// view := look_at_lh(Mat4, Vec3.{ 0, 0, -5 }, Vec3.ZERO, Vec3.Y);
// assert(approx_equal(transform_point(view, Vec3.ZERO), Vec3.{ 0, 0, 5 }, 1.0e-6));
//
// turn := look_at_lh(Mat3, Vec3.{ 0, 0, -5 }, Vec3.ZERO, Vec3.Y);
// assert(approx_equal(turn * Vec3.Z, Vec3.Z, 1.0e-6));
// ```
look_at_lh :: inline ($M: Type, eye: Vec(3, M.T), target: Vec(3, M.T), up: Vec(3, M.T)) -> M #modify {
    return is_view_target(M, "look_at_lh");
} {
    #if is_rotation_view(M) {
        return look_to_lh(M, target - eye, up);
    } else {
        return look_to_lh(M, eye, target - eye, up);
    }
}

// The view matrix of a right-handed camera at `eye` facing `direction` (any length), with `up`
// roughly up. `direction` and `up` must not be parallel.
//
// ```jai
// view := look_to_rh(Mat4, Vec3.ZERO, Vec3.X, Vec3.Y);
// assert(approx_equal(transform_vector(view, Vec3.X), Vec3.{ 0, 0, -1 }, 1.0e-6));
// ```
look_to_rh :: ($M: Type, eye: Vec(3, M.T), direction: Vec(3, M.T), up: Vec(3, M.T)) -> M #modify {
    return is_placement_target(M, "look_to_rh");
} {
    f := normalize(direction);
    s := normalize(cross(f, up));
    u := cross(s, f);
    return view_from_basis(M, s, u, -f, eye);
}

// The view matrix of a left-handed camera at `eye` facing `direction`.
//
// ```jai
// view := look_to_lh(Mat4, Vec3.ZERO, Vec3.X, Vec3.Y);
// assert(approx_equal(transform_vector(view, Vec3.X), Vec3.{ 0, 0, 1 }, 1.0e-6));
// ```
look_to_lh :: ($M: Type, eye: Vec(3, M.T), direction: Vec(3, M.T), up: Vec(3, M.T)) -> M #modify {
    return is_placement_target(M, "look_to_lh");
} {
    f := normalize(direction);
    s := normalize(cross(up, f));
    u := cross(f, s);
    return view_from_basis(M, s, u, f, eye);
}

// The rotation of a right-handed view that faces `direction` (any length), as a `Mat3` or `Quat`.
// `direction` and `up` must not be parallel.
//
// ```jai
// turn := look_to_rh(Quat, Vec3.X, Vec3.Y);
// assert(approx_equal(turn * Vec3.X, Vec3.NEG_Z, 1.0e-6));
// assert(approx_equal(look_to_rh(Mat3, Vec3.X, Vec3.Y) * Vec3.X, Vec3.NEG_Z, 1.0e-6));
// ```
look_to_rh :: ($M: Type, direction: Vec(3, M.T), up: Vec(3, M.T)) -> M #modify {
    return is_rotation_view_target(M, "look_to_rh");
} {
    f := normalize(direction);
    s := normalize(cross(f, up));
    u := cross(s, f);
    return rotation_from_basis(M, s, u, -f);
}

// The rotation of a left-handed view that faces `direction`, as a `Mat3` or `Quat`.
//
// ```jai
// turn := look_to_lh(Quat, Vec3.X, Vec3.Y);
// assert(approx_equal(turn * Vec3.X, Vec3.Z, 1.0e-6));
// ```
look_to_lh :: ($M: Type, direction: Vec(3, M.T), up: Vec(3, M.T)) -> M #modify {
    return is_rotation_view_target(M, "look_to_lh");
} {
    f := normalize(direction);
    s := normalize(cross(up, f));
    u := cross(f, s);
    return rotation_from_basis(M, s, u, f);
}

// A right-handed perspective projection with depth 0..1 (WebGPU, Vulkan, Metal, Direct3D): the
// vertical field of view `fov_y` in radians, `aspect` = width / height, and the distances to the
// near and far planes (both positive). A point at -near lands at depth 0 and one at -far at 1.
//
// ```jai
// proj := perspective_rh_zo(Mat4, 1.5707964, 2, 1, 10);
// assert(approx_equal(project_point(proj, Vec3.{ 0, 0, -10 }).z, 1, 1.0e-6));
// assert(approx_equal(swizzle(project_point(proj, Vec3.{ 2, 1, -1 }), "xy"), Vec2.{ 1, 1 }, 1.0e-6));
// ```
perspective_rh_zo :: ($M: Type, fov_y: M.T, aspect: M.T, near: M.T, far: M.T) -> M #modify {
    return is_projection_target(M, "perspective_rh_zo");
} {
    h := 1 / Math.tan(fov_y * 0.5);
    r := far / (near - far);
    return projection(M, h / aspect, h, r, -1, r * near);
}

// A left-handed perspective projection with depth 0..1: a point at +near lands at depth 0 and one
// at +far at 1.
//
// ```jai
// proj := perspective_lh_zo(Mat4, 1.5707964, 1, 1, 10);
// assert(approx_equal(project_point(proj, Vec3.{ 0, 0, 1 }).z, 0, 1.0e-6));
// ```
perspective_lh_zo :: ($M: Type, fov_y: M.T, aspect: M.T, near: M.T, far: M.T) -> M #modify {
    return is_projection_target(M, "perspective_lh_zo");
} {
    h := 1 / Math.tan(fov_y * 0.5);
    r := far / (far - near);
    return projection(M, h / aspect, h, r, 1, -r * near);
}

// A right-handed perspective projection with depth -1..1 (OpenGL): a point at -near lands at -1
// and one at -far at 1.
//
// ```jai
// proj := perspective_rh_no(Mat4, 1.5707964, 1, 1, 10);
// assert(approx_equal(project_point(proj, Vec3.{ 0, 0, -1 }).z, -1, 1.0e-6));
// ```
perspective_rh_no :: ($M: Type, fov_y: M.T, aspect: M.T, near: M.T, far: M.T) -> M #modify {
    return is_projection_target(M, "perspective_rh_no");
} {
    h := 1 / Math.tan(fov_y * 0.5);
    k := 1 / (near - far);
    return projection(M, h / aspect, h, (near + far) * k, -1, 2 * near * far * k);
}

// A left-handed perspective projection with depth -1..1: a point at +near lands at -1 and one at
// +far at 1.
//
// ```jai
// proj := perspective_lh_no(Mat4, 1.5707964, 1, 1, 10);
// assert(approx_equal(project_point(proj, Vec3.{ 0, 0, 10 }).z, 1, 1.0e-6));
// ```
perspective_lh_no :: ($M: Type, fov_y: M.T, aspect: M.T, near: M.T, far: M.T) -> M #modify {
    return is_projection_target(M, "perspective_lh_no");
} {
    h := 1 / Math.tan(fov_y * 0.5);
    k := 1 / (far - near);
    return projection(M, h / aspect, h, (far + near) * k, 1, -2 * near * far * k);
}

// A right-handed perspective projection with reversed depth and no far plane: a point at -near
// lands at depth 1 and depth falls toward 0 with distance. With a float depth buffer cleared to 0
// and a `greater` depth test, this keeps precision at every distance.
//
// ```jai
// proj := perspective_infinite_reverse_rh_zo(Mat4, 1.5707964, 1, 0.1);
// assert(approx_equal(project_point(proj, Vec3.{ 0, 0, -0.1 }).z, 1, 1.0e-6));
// assert(project_point(proj, Vec3.{ 0, 0, -1000 }).z < 0.001);
// ```
perspective_infinite_reverse_rh_zo :: ($M: Type, fov_y: M.T, aspect: M.T, near: M.T) -> M #modify {
    return is_projection_target(M, "perspective_infinite_reverse_rh_zo");
} {
    h := 1 / Math.tan(fov_y * 0.5);
    return projection(M, h / aspect, h, 0, -1, near);
}

// The left-handed form of [perspective_infinite_reverse_rh_zo]: a point at +near lands at depth 1.
//
// ```jai
// proj := perspective_infinite_reverse_lh_zo(Mat4, 1.5707964, 1, 0.1);
// assert(approx_equal(project_point(proj, Vec3.{ 0, 0, 0.1 }).z, 1, 1.0e-6));
// ```
perspective_infinite_reverse_lh_zo :: ($M: Type, fov_y: M.T, aspect: M.T, near: M.T) -> M #modify {
    return is_projection_target(M, "perspective_infinite_reverse_lh_zo");
} {
    h := 1 / Math.tan(fov_y * 0.5);
    return projection(M, h / aspect, h, 0, 1, near);
}

// A right-handed orthographic projection with depth 0..1: the box from (`left`, `bottom`, -`near`)
// to (`right`, `top`, -`far`) becomes x and y in -1..1 and depth 0..1.
//
// ```jai
// proj := orthographic_rh_zo(Mat4, -2, 2, -1, 1, 0, 10);
// assert(approx_equal(transform_point(proj, Vec3.{ 2, 1, -10 }), Vec3.{ 1, 1, 1 }, 1.0e-6));
// ```
orthographic_rh_zo :: ($M: Type, left: M.T, right: M.T, bottom: M.T, top: M.T, near: M.T, far: M.T) -> M #modify {
    return is_projection_target(M, "orthographic_rh_zo");
} {
    k := 1 / (near - far);
    return orthographic(M, left, right, bottom, top, k, k * near);
}

// A left-handed orthographic projection with depth 0..1: depth runs from +`near` to +`far`.
//
// ```jai
// proj := orthographic_lh_zo(Mat4, -2, 2, -1, 1, 0, 10);
// assert(approx_equal(transform_point(proj, Vec3.{ 2, 1, 10 }), Vec3.{ 1, 1, 1 }, 1.0e-6));
// ```
orthographic_lh_zo :: ($M: Type, left: M.T, right: M.T, bottom: M.T, top: M.T, near: M.T, far: M.T) -> M #modify {
    return is_projection_target(M, "orthographic_lh_zo");
} {
    k := 1 / (far - near);
    return orthographic(M, left, right, bottom, top, k, -k * near);
}

// A right-handed orthographic projection with depth -1..1 (OpenGL).
//
// ```jai
// proj := orthographic_rh_no(Mat4, -2, 2, -1, 1, 0, 10);
// assert(approx_equal(transform_point(proj, Vec3.{ -2, -1, 0 }), Vec3.{ -1, -1, -1 }, 1.0e-6));
// ```
orthographic_rh_no :: ($M: Type, left: M.T, right: M.T, bottom: M.T, top: M.T, near: M.T, far: M.T) -> M #modify {
    return is_projection_target(M, "orthographic_rh_no");
} {
    k := 1 / (far - near);
    return orthographic(M, left, right, bottom, top, -2 * k, -(far + near) * k);
}

// A left-handed orthographic projection with depth -1..1.
//
// ```jai
// proj := orthographic_lh_no(Mat4, -2, 2, -1, 1, 0, 10);
// assert(approx_equal(transform_point(proj, Vec3.{ 2, 1, 10 }), Vec3.{ 1, 1, 1 }, 1.0e-6));
// ```
orthographic_lh_no :: ($M: Type, left: M.T, right: M.T, bottom: M.T, top: M.T, near: M.T, far: M.T) -> M #modify {
    return is_projection_target(M, "orthographic_lh_no");
} {
    k := 1 / (far - near);
    return orthographic(M, left, right, bottom, top, 2 * k, -(far + near) * k);
}

// A right-handed perspective projection with depth 0..1 from the edges of the near plane, which may
// be off-center: `left`, `right`, `bottom` and `top` are measured at distance `near` in front of
// the camera. A point at -near lands at depth 0 and one at -far at 1.
//
// ```jai
// proj := frustum_rh_zo(Mat4, -1, 1, -1, 1, 1, 10);
// assert(approx_equal(project_point(proj, Vec3.{ 1, 1, -1 }), Vec3.{ 1, 1, 0 }, 1.0e-6));
// assert(approx_equal(project_point(proj, Vec3.{ -10, -10, -10 }), Vec3.{ -1, -1, 1 }, 1.0e-6));
// ```
frustum_rh_zo :: ($M: Type, left: M.T, right: M.T, bottom: M.T, top: M.T, near: M.T, far: M.T) -> M #modify {
    return is_projection_target(M, "frustum_rh_zo");
} {
    r := far / (near - far);
    return frustum(M, left, right, bottom, top, near, r, r * near, -1);
}

// A left-handed perspective projection with depth 0..1 from the edges of the near plane.
//
// ```jai
// proj := frustum_lh_zo(Mat4, -1, 1, -1, 1, 1, 10);
// assert(approx_equal(project_point(proj, Vec3.{ 1, 1, 1 }), Vec3.{ 1, 1, 0 }, 1.0e-6));
// ```
frustum_lh_zo :: ($M: Type, left: M.T, right: M.T, bottom: M.T, top: M.T, near: M.T, far: M.T) -> M #modify {
    return is_projection_target(M, "frustum_lh_zo");
} {
    r := far / (far - near);
    return frustum(M, left, right, bottom, top, near, r, -r * near, 1);
}

// A right-handed perspective projection with depth -1..1 (OpenGL) from the edges of the near plane.
//
// ```jai
// proj := frustum_rh_no(Mat4, -1, 1, -1, 1, 1, 10);
// assert(approx_equal(project_point(proj, Vec3.{ 1, 1, -1 }), Vec3.{ 1, 1, -1 }, 1.0e-6));
// ```
frustum_rh_no :: ($M: Type, left: M.T, right: M.T, bottom: M.T, top: M.T, near: M.T, far: M.T) -> M #modify {
    return is_projection_target(M, "frustum_rh_no");
} {
    k := 1 / (near - far);
    return frustum(M, left, right, bottom, top, near, (near + far) * k, 2 * near * far * k, -1);
}

// A left-handed perspective projection with depth -1..1 from the edges of the near plane.
//
// ```jai
// proj := frustum_lh_no(Mat4, -1, 1, -1, 1, 1, 10);
// assert(approx_equal(project_point(proj, Vec3.{ 1, 1, 1 }), Vec3.{ 1, 1, -1 }, 1.0e-6));
// ```
frustum_lh_no :: ($M: Type, left: M.T, right: M.T, bottom: M.T, top: M.T, near: M.T, far: M.T) -> M #modify {
    return is_projection_target(M, "frustum_lh_no");
} {
    k := 1 / (far - near);
    return frustum(M, left, right, bottom, top, near, (far + near) * k, -2 * near * far * k, 1);
}

// A right-handed perspective projection with depth 0..1 and no far plane: a point at -near lands at
// depth 0 and depth rises toward 1 with distance.
//
// ```jai
// proj := perspective_infinite_rh_zo(Mat4, 1.5707964, 1, 0.1);
// assert(approx_equal(project_point(proj, Vec3.{ 0, 0, -0.1 }).z, 0, 1.0e-6));
// assert(project_point(proj, Vec3.{ 0, 0, -1000 }).z > 0.9999);
// ```
perspective_infinite_rh_zo :: ($M: Type, fov_y: M.T, aspect: M.T, near: M.T) -> M #modify {
    return is_projection_target(M, "perspective_infinite_rh_zo");
} {
    h := 1 / Math.tan(fov_y * 0.5);
    return projection(M, h / aspect, h, -1, -1, -near);
}

// The left-handed form of [perspective_infinite_rh_zo]: a point at +near lands at depth 0.
//
// ```jai
// proj := perspective_infinite_lh_zo(Mat4, 1.5707964, 1, 0.1);
// assert(approx_equal(project_point(proj, Vec3.{ 0, 0, 0.1 }).z, 0, 1.0e-6));
// ```
perspective_infinite_lh_zo :: ($M: Type, fov_y: M.T, aspect: M.T, near: M.T) -> M #modify {
    return is_projection_target(M, "perspective_infinite_lh_zo");
} {
    h := 1 / Math.tan(fov_y * 0.5);
    return projection(M, h / aspect, h, 1, 1, -near);
}

#scope_module

is_projection_target :: (M: Type, what: string) -> bool, string {
    ok, _ := is_matrix_type(M);
    if ok && matrix_size(M) == 4 return true, "";
    return false, tprint("Linear: % gives a Mat4 or DMat4, not %", what, short_name(M));
}

// A `Mat3` or `Quat` (or their float64 forms): a view with a rotation and no position.
is_rotation_view :: (M: Type) -> bool {
    if is_quaternion(M) return true;
    ok, _ := is_matrix_type(M);
    return ok && matrix_size(M) == 3;
}

is_rotation_view_target :: (M: Type, what: string) -> bool, string {
    if is_rotation_view(M) return true, "";
    return false, tprint("Linear: % without an eye gives a Mat3 or Quat (or their float64 forms), not %; a Mat4 or Affine3 view also needs the eye position", what, short_name(M));
}

is_view_target :: (M: Type, what: string) -> bool, string {
    if is_rotation_view(M) return true, "";
    return is_placement_target(M, what);
}

// The rotation part of a view as a `Mat3`, or as a quaternion for a `Quat`.
rotation_from_basis :: inline ($M: Type, right: Vec(3, $T), up: Vec(3, T), back: Vec(3, T)) -> M {
    rotation := from_rows(right, up, back);

    #if is_quaternion(M) {
        return from_mat(M, rotation);
    } else {
        return convert(M, rotation);
    }
}

// The camera basis (`right`, `up`, `back`, rows of the rotation) and the camera position as a
// view transform.
view_from_basis :: inline ($M: Type, right: Vec(3, $T), up: Vec(3, T), back: Vec(3, T), eye: Vec(3, T)) -> M {
    rotation := from_rows(right, up, back);
    offset := -(rotation * eye);

    #if is_affine(M) {
        result: M = ---;
        result.basis, result.origin = convert(type_of(result.basis), rotation), convert(type_of(result.origin), offset);
        return result;
    } else {
        return from_cols(extend(rotation.cols[0], 0), extend(rotation.cols[1], 0), extend(rotation.cols[2], 0), extend(offset, 1));
    }
}

// A perspective matrix: x and y scales, the depth scale and offset, and the sign of `w` (-1 when
// the camera looks down -Z).
projection :: inline ($M: Type, x: M.T, y: M.T, depth_scale: M.T, w_sign: M.T, depth_offset: M.T) -> M {
    result := M.ZERO;
    result.cols[0].x = x;
    result.cols[1].y = y;
    result.cols[2].z = depth_scale;
    result.cols[2].w = w_sign;
    result.cols[3].z = depth_offset;

    return result;
}

orthographic :: inline ($M: Type, left: M.T, right: M.T, bottom: M.T, top: M.T, depth_scale: M.T, depth_offset: M.T) -> M {
    width := 1 / (right - left);
    height := 1 / (top - bottom);
    result: M;
    result.cols[0].x = 2 * width;
    result.cols[1].y = 2 * height;
    result.cols[2].z = depth_scale;
    result.cols[3] = .{ -(left + right) * width, -(top + bottom) * height, depth_offset, 1 };

    return result;
}

// A frustum from the edges of the near plane: x and y scales, the off-center terms, depth scale and
// offset, and the sign of `w`.
frustum :: inline ($M: Type, left: M.T, right: M.T, bottom: M.T, top: M.T, near: M.T, depth_scale: M.T, depth_offset: M.T, w_sign: M.T) -> M {
    width := 1 / (right - left);
    height := 1 / (top - bottom);
    a := (right + left) * width;
    b := (top + bottom) * height;
    result := M.ZERO;
    result.cols[0].x = 2 * near * width;
    result.cols[1].y = 2 * near * height;
    result.cols[2] = .{ a * -w_sign, b * -w_sign, depth_scale, w_sign };
    result.cols[3].z = depth_offset;

    return result;
}
