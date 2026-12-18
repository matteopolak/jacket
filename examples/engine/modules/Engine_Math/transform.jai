// Transforms: a position, a rotation and a scale, and the matrices made from them.
//
// Matrices are `Extensions/Linear`'s `Mat4`: column-major, so `m.e` is already the order WGSL
// reads (`mat4x4f`), and `m.cols[3]` is the translation. The rotations here are built with the
// deterministic `dsincos`, so they are the same bits on every target; Linear's own
// `from_axis_angle` and `from_euler` call the platform's sine and cosine.

// Where something is, how it is turned and how big it is. Applied as scale, then rotation, then
// translation.
//
// ```jai
// t := Transform.{ position = Vec3.{ 0, 1, 0 }, scale = Vec3.{ 2, 2, 2 } };
// assert(transform_point(t, Vec3.{ 1, 0, 0 }) == Vec3.{ 2, 1, 0 });
// ```
Transform :: struct {
    position: Vec3;
    rotation: Quat;
    scale: Vec3 = .{ 1, 1, 1 };
}

// The identity transform.
TRANSFORM_IDENTITY :: Transform.{};

// A rotation of `angle` radians about the unit vector `axis`, computed deterministically.
//
// ```jai
// q := quat_axis_angle(Vec3.Y, PI);
// assert(approx_equal(q * Vec3.X, Vec3.NEG_X, 0.0001));
// ```
quat_axis_angle :: (axis: Vec3, angle: float) -> Quat {
    s, c := dsincos(angle * 0.5);
    return .{ axis.x * s, axis.y * s, axis.z * s, c };
}

// A rotation from Euler angles in radians: `pitch` about x, then `yaw` about y, then `roll` about z
// (applied roll first), like Linear's `from_euler(Quat, .YXZ, yaw, pitch, roll)` but deterministic.
//
// ```jai
// q := quat_euler(0, PI / 2, 0);
// assert(approx_equal(q * Vec3.Z, Vec3.X, 0.0001));
// ```
quat_euler :: (pitch: float, yaw: float, roll: float) -> Quat {
    return quat_axis_angle(Vec3.Y, yaw) * quat_axis_angle(Vec3.X, pitch) * quat_axis_angle(Vec3.Z, roll);
}

// Yaw, pitch and roll (radians) of a rotation, the inverse of `quat_euler`, deterministically.
//
// ```jai
// pitch, yaw, roll := quat_to_euler(quat_euler(0.3, 0.5, 0.1));
// assert(approx_equal(pitch, 0.3, 0.001) && approx_equal(yaw, 0.5, 0.001) && approx_equal(roll, 0.1, 0.001));
// ```
quat_to_euler :: (q: Quat) -> pitch: float, yaw: float, roll: float {
    m := from_quat(Mat3, q);
    // m = Ry * Rx * Rz; row 1 of column 2 is -sin(pitch).
    pitch := dasin(-m.cols[2].y);
    yaw := datan2(m.cols[2].x, m.cols[2].z);
    roll := datan2(m.cols[0].y, m.cols[1].y);

    return pitch, yaw, roll;
}

// A rotation whose forward axis (-z) looks along `forward`, with `up` as the up hint.
//
// ```jai
// q := quat_look(Vec3.NEG_Z, Vec3.Y);
// assert(approx_equal(q.w, 1, 0.0001));
// ```
quat_look :: (forward: Vec3, up := Vec3.Y) -> Quat {
    f := normalize(forward);
    r := cross(f, up);

    if length_squared(r) < 0.000001 r = cross(f, Vec3.X);

    r = normalize(r);
    u := cross(r, f);

    // The columns of the rotation are right, up and back (-forward).
    return normalize_or(from_mat(Quat, from_cols(r, u, -f)), Quat.IDENTITY);
}

// The matrix of a transform: scale, then rotate, then translate.
//
// ```jai
// m := transform_matrix(Transform.{ position = Vec3.{ 1, 2, 3 } });
// assert(m.cols[3] == Vec4.{ 1, 2, 3, 1 });
// ```
transform_matrix :: (t: Transform) -> Mat4 {
    return from_scale_rotation_translation(Mat4, t.scale, t.rotation, t.position);
}

// `child` expressed in the space `parent` is in: the parent applied after the child.
//
// ```jai
// parent := Transform.{ position = Vec3.{ 10, 0, 0 } };
// child := Transform.{ position = Vec3.{ 1, 0, 0 } };
// assert(compose(parent, child).position == Vec3.{ 11, 0, 0 });
// ```
compose :: (parent: Transform, child: Transform) -> Transform {
    result: Transform;
    result.position = parent.position + parent.rotation * (child.position * parent.scale);
    result.rotation = normalize_or(parent.rotation * child.rotation, Quat.IDENTITY);
    result.scale = parent.scale * child.scale;

    return result;
}

// The transform that undoes `t` (exact for uniform scale).
//
// ```jai
// t := Transform.{ position = Vec3.{ 1, 2, 3 }, rotation = quat_axis_angle(Vec3.Y, 1) };
// back := compose(inverse(t), t);
// assert(approx_equal(back.position, Vec3.ZERO, 0.0001));
// ```
inverse :: (t: Transform) -> Transform {
    result: Transform;
    result.rotation = conjugate(t.rotation);
    result.scale = 1 / t.scale;
    result.position = (result.rotation * -t.position) * result.scale;

    return result;
}

// A point moved by the transform.
transform_point :: (t: Transform, p: Vec3) -> Vec3 {
    return t.position + t.rotation * (p * t.scale);
}

// A direction turned (and scaled) by the transform, without its translation.
transform_direction :: (t: Transform, d: Vec3) -> Vec3 {
    return t.rotation * (d * t.scale);
}

// The transform between `a` and `b`; positions and scales linearly, rotations by nlerp.
lerp_transform :: (a: Transform, b: Transform, t: float) -> Transform {
    result: Transform;
    result.position = mix(a.position, b.position, t);
    result.rotation = nlerp(a.rotation, b.rotation, t);
    result.scale = mix(a.scale, b.scale, t);

    return result;
}

// The direction the transform faces (-z).
forward :: (t: Transform) -> Vec3 {
    return t.rotation * Vec3.NEG_Z;
}

// The transform's up direction (+y).
up :: (t: Transform) -> Vec3 {
    return t.rotation * Vec3.Y;
}

// The transform's right direction (+x).
right :: (t: Transform) -> Vec3 {
    return t.rotation * Vec3.X;
}

// A view matrix for an eye at `eye` with the rotation `rotation` (the inverse of its transform).
//
// ```jai
// v := view_matrix(Vec3.{ 0, 0, 5 }, Quat.IDENTITY);
// assert(transform_point(v, Vec3.ZERO) == Vec3.{ 0, 0, -5 });
// ```
view_matrix :: (eye: Vec3, rotation: Quat) -> Mat4 {
    return transform_matrix(inverse(Transform.{ position = eye, rotation = rotation }));
}
