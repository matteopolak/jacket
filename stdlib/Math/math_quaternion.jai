#import "Basic";

// Returns whether every component of `a` equals the matching component of `b`.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:130], [@beattiecameron/gltf_parser, example.jai:63], [@sjbarras/gltf_parser, example.jai:63]
operator == :: (a: Quaternion, b: Quaternion) -> bool {
    return a.x == b.x && a.y == b.y && a.z == b.z && a.w == b.w;
}

// Adds `a` and `b` component by component.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:207], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, axis_aligned_bounding_box.jai:121]
operator + :: (a: Quaternion, b: Quaternion) -> Quaternion {
    return .{ a.x + b.x, a.y + b.y, a.z + b.z, a.w + b.w };
}

// Subtracts `b` from `a` component by component.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:124], [@4iwen/raytracing, main.jai:7], [@jai-toolbox/math, axis_aligned_bounding_box.jai:29]
operator - :: (a: Quaternion, b: Quaternion) -> Quaternion {
    return .{ a.x - b.x, a.y - b.y, a.z - b.z, a.w - b.w };
}

// Negates every component of `a`.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:124], [@4iwen/raytracing, main.jai:7], [@jai-toolbox/math, axis_aligned_bounding_box.jai:29]
operator - :: (a: Quaternion) -> Quaternion {
    return .{ -a.x, -a.y, -a.z, -a.w };
}

// Multiplies every component of `a` by `k`. The factor can come first.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Quaternion, k: float) -> Quaternion #symmetric {
    return .{ a.x * k, a.y * k, a.z * k, a.w * k };
}

// The Hamilton product: `a * b` applies `b`'s rotation first, then `a`'s.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Quaternion, b: Quaternion) -> Quaternion {
    vector := a.w * b.xyz + b.w * a.xyz + cross(a.xyz, b.xyz);
    return .{ vector.x, vector.y, vector.z, a.w * b.w - dot_product(a.xyz, b.xyz) };
}

// The dot product of two vectors (or two quaternions), the sum of the products of matching components. For unit vectors it is the cosine of the angle between them. Also spelled `dot`.
//
// ```jai
// assert(dot_product(xyz(1, 2, 3), xyz(4, 5, 6)) == 32);
// assert(dot(xy(1, 0), xy(0, 1)) == 0);
// ```
// Sources: [@jblow-stream-2025-09-28-kick-out-jams, 1:18:06], [@tracemyers/ack, math/vector.jai:22], [@jdiaz97/bombjai, src/gfx/camera3d.jai:20]
dot_product :: (a: Quaternion, b: Quaternion) -> float {
    return a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w;
} @UseResult

// The Euclidean length of a vector or quaternion. The sum of squares is scaled by the largest component first, so a vector of huge or tiny components does not overflow or underflow in the middle: `length(xy(FLOAT32_MAX, FLOAT32_MAX))` is about 4.8e38, which does not fit a `float`, so it is infinity. Any NaN component gives NaN, and an infinite one infinity (unless there is a NaN as well).
//
// ```jai
// assert(length(xy(3, 4)) == 5);
// assert(length(xyzw(1, 1, 1, 1)) == 2);
// assert(length(xyz(0, 0, 0)) == 0);
// assert(isinf(length(xy(FLOAT32_INFINITY, 1))));
// ```
// Sources: [@jai-toolbox/math, module.jai:545], [@qiekn/jai-software-raytracer, src/main.jai:25], [@carterhall/ender, main.jai:403]
length :: (a: Quaternion) -> float {
    return length(xyzw(a.x, a.y, a.z, a.w));
} @UseResult

// Scales `*q` to length 1 in place and returns its old length. A zero quaternion becomes the
// identity.
//
// - q: the quaternion to normalize.

// Normalizes a quaternion in place and returns the length it had. A quaternion of length zero is set to the identity `Quaternion.{}` instead of dividing by zero.
//
// ```jai
// q := Quaternion.{ 0, 0, 0, 2 };
// assert(normalize_or_identity(*q) == 2 && q == Quaternion.{ 0, 0, 0, 1 });
// z := Quaternion.{ 0, 0, 0, 0 };
// normalize_or_identity(*z);
// assert(z == Quaternion.{});
// ```
// Sources: [@irvingwash/metal, modules/More_Math/module.jai:37], [@4iwen/voxerra, engine/ui/widgets.jai:117], [@carterhall/ender, main.jai:227]
normalize_or_identity :: (q: *Quaternion) -> float {
    wide := length_wide(q.*);
    n := cast(float) wide;

    if wide == 0 q.* = .{};
    else {
        for *coefficient: q.component coefficient.* = cast(float) (cast(float64) coefficient.* / wide);
    }

    return n;
}

// The linear interpolation `a + (b - a) * t`: `a` at `t = 0`, `b` at `t = 1`. `t` is not clamped, so values outside [0, 1] extrapolate. Works on `float`, `float64`, vectors, `Matrix3` (element by element) and quaternions (a plain component interpolation that is not normalized; see `nlerp` and `slerp`).
//
// ```jai
// assert(lerp(10.0, 20.0, 0.25) == 12.5);
// assert(lerp(10.0, 20.0, 2.0) == 30);
// assert(lerp(xyz(0, 0, 0), xyz(2, 4, 6), 0.5) == xyz(1, 2, 3));
// ```
// Sources: [@4iwen/raytracing, main.jai:32], [@jai-toolbox/math, module.jai:28], [@arjenwitteveen/jai-midi, examples/keys.jai:166]
lerp :: (a: Quaternion, b: Quaternion, t: float) -> Quaternion {
    return .{ lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.z, b.z, t), lerp(a.w, b.w, t) };
} @UseResult

// Interpolates linearly, then normalizes the result.
//
// - p0: the quaternion at `fraction` 0.
// - p1: the quaternion at `fraction` 1.
// - fraction: how far from `p0` to `p1`, from 0 to 1.

// Interpolates between two quaternions by blending their components and normalizing the result: cheap, with a non-constant angular speed. It does not take the shorter way around: if the two quaternions are more than 90 degrees apart (negative `dot_product`), negate one first, as `slerp` does.
//
// ```jai
// a := Quaternion.{};
// b: Quaternion;
// set_from_axis_and_angle(*b, xyz(0, 0, 1), PI / 2);
// m := nlerp(a, b, 0.5);
// assert(abs(length(m) - 1) < 0.0001);
// assert(nlerp(a, b, 0) == a);
// ```
// Sources: [@tracemyers/ack, math/orientation.jai:303], [@bqwstt/cutengine, src/game/game.jai:53], [@tracemyers/big-mango, modules/Red_Mango_Core/math.jai:475]
nlerp :: inline (p0: Quaternion, p1: Quaternion, fraction: float) -> Quaternion {
    q := lerp(p0, p1, fraction);
    normalize_or_identity(*q);
    return q;
}

// Interpolates along the shorter arc at constant angular speed. Falls back to `nlerp` when the two
// are nearly parallel.
//
// - start: the quaternion at `t` 0.
// - end: the quaternion at `t` 1.
// - t: how far from `start` to `end`, from 0 to 1.

// Spherical interpolation between two unit quaternions: constant angular speed from `start` at `t = 0` to `end` at `t = 1`. If the two are on opposite sides (negative dot product) it interpolates towards the negated `end`, so it takes the shorter rotation. Very close quaternions use `nlerp` to avoid dividing by a near-zero sine. The inputs must be unit length; `t` outside [0, 1] extrapolates.
//
// ```jai
// a := Quaternion.{};
// b: Quaternion;
// set_from_axis_and_angle(*b, xyz(0, 0, 1), PI / 2);
// half := slerp(a, b, 0.5);
// _, _, _, angle := get_axis_and_angle(half);
// assert(abs(angle - PI64 / 4) < 0.0001);
// ```
// Sources: [@irvingwash/metal, source/animation.jai:150], [@tracemyers/ack, math/orientation.jai:305], [@tracemyers/big-mango, modules/Red_Mango_Core/math.jai:477]
slerp :: (start: Quaternion, end: Quaternion, t: float) -> Quaternion {
    d := dot_product(start, end);
    e := end;

    if d < 0 {
        d = -d;
        e = .{ -e.x, -e.y, -e.z, -e.w };
    }

    // Close enough to parallel that the sine in the slerp weights would be nearly zero.
    NEARLY_PARALLEL :: 0.9995;

    if d > NEARLY_PARALLEL return nlerp(start, e, t);

    a := acos(clamp(d, -1.0, 1.0));
    s := sin(a);
    u := sin((1 - t) * a) / s;
    v := sin(t * a) / s;

    return .{ start.x * u + e.x * v, start.y * u + e.y * v, start.z * u + e.z * v, start.w * u + e.w * v };
}

// Sets `*q` to a rotation about an axis. The axis is not normalized, so pass a unit vector.
//
// - q: the quaternion to write.
// - v: the rotation axis.
// - theta: the angle in radians.

// Sets a quaternion to the rotation by `theta` radians about `v` (or `x, y, z`), counter-clockwise looking down the axis. The axis must be unit length; it is not normalized here.
//
// ```jai
// q: Quaternion;
// set_from_axis_and_angle(*q, xyz(0, 0, 1), PI);
// assert(abs(q.z - 1) < 0.0001 && abs(q.w) < 0.0001);
// set_from_axis_and_angle(*q, 1, 0, 0, 0);
// assert(q == Quaternion.{});
// ```
// Sources: [@autols/autolib, physics.jai:262], [@alecgoncharow/tinyrenderer-jai, src/main.jai:53], [@carterhall/ender, main.jai:223]
set_from_axis_and_angle :: (q: *Quaternion, v: Vector3, theta: float) {
    s := sin(theta / 2);

    q.x = v.x * s;
    q.y = v.y * s;
    q.z = v.z * s;
    q.w = cos(theta / 2);
}

// Sets `*q` to a rotation about an axis. The axis is not normalized, so pass a unit vector.
//
// - q: the quaternion to write.
// - x: the x of the rotation axis.
// - y: the y of the rotation axis.
// - z: the z of the rotation axis.
// - theta: the angle in radians.

// Sets a quaternion to the rotation by `theta` radians about `v` (or `x, y, z`), counter-clockwise looking down the axis. The axis must be unit length; it is not normalized here.
//
// ```jai
// q: Quaternion;
// set_from_axis_and_angle(*q, xyz(0, 0, 1), PI);
// assert(abs(q.z - 1) < 0.0001 && abs(q.w) < 0.0001);
// set_from_axis_and_angle(*q, 1, 0, 0, 0);
// assert(q == Quaternion.{});
// ```
// Sources: [@autols/autolib, physics.jai:262], [@alecgoncharow/tinyrenderer-jai, src/main.jai:53], [@carterhall/ender, main.jai:223]
set_from_axis_and_angle :: inline (q: *Quaternion, x: float, y: float, z: float, theta: float) {
    set_from_axis_and_angle(q, .{ x, y, z }, theta);
}

// Returns the unit axis and the angle in radians of the rotation. A quaternion with no rotation
// part gives the axis (1, 0, 0) and angle 0.
//
// - q: the rotation to read.

// Returns the rotation of a quaternion as `x, y, z, theta`: a unit axis and the angle in radians, in `float64`. The identity (no rotation) gives the axis `(1, 0, 0)` and angle 0. The quaternion should be unit length; for a quaternion with negative `w` the angle is above pi (the rotation the other way round).
//
// ```jai
// q: Quaternion;
// set_from_axis_and_angle(*q, xyz(0, 1, 0), 1.0);
// x, y, z, theta := get_axis_and_angle(q);
// assert(abs(y - 1) < 0.0001 && abs(x) < 0.0001 && abs(z) < 0.0001 && abs(theta - 1) < 0.0001);
// ```
// Sources: [@autols/autolib, physics.jai:610]
get_axis_and_angle :: (q: Quaternion) -> x: float64, y: float64, z: float64, theta: float64 {
    // Widened before squaring: the squares of a tiny rotation are below the range of `float`.
    x := cast(float64) q.x;
    y := cast(float64) q.y;
    z := cast(float64) q.z;
    s := sqrt(x * x + y * y + z * z);

    if s == 0 return 1, 0, 0, 0;

    return x / s, y / s, z / s, 2 * atan2(s, cast(float64) q.w);
}

// Negates the vector part. For a unit quaternion this is the inverse rotation.
//
// - q: the quaternion to conjugate.

// The conjugate `(-x, -y, -z, w)`. For a unit quaternion this is the inverse rotation.
//
// ```jai
// q: Quaternion;
// set_from_axis_and_angle(*q, xyz(0, 0, 1), 1.0);
// p := q * conjugate(q);
// assert(abs(p.w - 1) < 0.0001 && abs(p.z) < 0.0001);
// ```
// Sources: [@tracemyers/ack, entity/component.jai:199], [@breush/lava-jai, modules/Chamber/linear-algebra/mat.jai:97], [@dirthutgames/emberborn-voxel, src/math/math.jai:97]
conjugate :: (q: Quaternion) -> Quaternion {
    return .{ -q.x, -q.y, -q.z, q.w };
}

// Rotates a vector or a matrix.
//
// - `rotate(v: Vector2, theta)` turns the vector counter-clockwise by `theta` radians; a pointer rotates in place.
// - `rotate(v: Vector3, q)` applies a unit quaternion `q`; a pointer rotates in place.
// - `rotate(m: Matrix3 or Matrix4, q)` returns `m * rotation_matrix(q)`, so the rotation is applied before `m`'s own transform.
//
// ```jai
// v := rotate(xy(1, 0), PI / 2);
// assert(abs(v.x) < 0.0001 && abs(v.y - 1) < 0.0001);
//
// q: Quaternion;
// set_from_axis_and_angle(*q, xyz(0, 0, 1), PI);
// w := rotate(xyz(1, 0, 0), q);
// assert(abs(w.x + 1) < 0.0001 && abs(w.y) < 0.0001);
// ```
// Sources: [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 1:15:04], [@carterhall/ender, main.jai:241], [@ksnnacar/enet-jai, examples/render_to_texture.jai:183]
rotate :: (v: Vector3, q: Quaternion) -> Vector3 {
    u := q.xyz;
    t := 2 * cross(u, v);
    return v + q.w * t + cross(u, t);
}

// Rotates a vector or a matrix.
//
// - `rotate(v: Vector2, theta)` turns the vector counter-clockwise by `theta` radians; a pointer rotates in place.
// - `rotate(v: Vector3, q)` applies a unit quaternion `q`; a pointer rotates in place.
// - `rotate(m: Matrix3 or Matrix4, q)` returns `m * rotation_matrix(q)`, so the rotation is applied before `m`'s own transform.
//
// ```jai
// v := rotate(xy(1, 0), PI / 2);
// assert(abs(v.x) < 0.0001 && abs(v.y - 1) < 0.0001);
//
// q: Quaternion;
// set_from_axis_and_angle(*q, xyz(0, 0, 1), PI);
// w := rotate(xyz(1, 0, 0), q);
// assert(abs(w.x + 1) < 0.0001 && abs(w.y) < 0.0001);
// ```
// Sources: [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 1:15:04], [@carterhall/ender, main.jai:241], [@ksnnacar/enet-jai, examples/render_to_texture.jai:183]
rotate :: (v: *Vector3, q: Quaternion) {
    v.* = rotate(v.*, q);
}

// Writes the rotation into the upper-left 3x3 of `*m`. Other entries are left alone.
//
// - m: the matrix to write.
// - q: the rotation, expected to be a unit quaternion.

// Writes the 3x3 rotation matrix of a unit quaternion into a `Matrix3` or any matrix with the 3x3 fields (a `Matrix4` keeps the rest of it unchanged). The matrix then rotates column vectors: `m * v` equals `rotate(v, q)`.
//
// ```jai
// q: Quaternion;
// set_from_axis_and_angle(*q, xyz(0, 0, 1), PI / 2);
// m: Matrix3;
// set_rotation(*m, q);
// v := m * xyz(1, 0, 0);
// assert(abs(v.x) < 0.0001 && abs(v.y - 1) < 0.0001);
// ```
// Sources: [@yasinkaraaslan/gaco, examples/screenshot/camera.jai:38], [@bhattaraiashish/pixl, source/scene.jai:717]
set_rotation :: (m: *$T/interface AnyMatrix3, q: Quaternion) {
    x := q.x;
    y := q.y;
    z := q.z;
    w := q.w;

    m._11 = 1 - 2 * (y * y + z * z);
    m._12 = 2 * (x * y - z * w);
    m._13 = 2 * (x * z + y * w);
    m._21 = 2 * (x * y + z * w);
    m._22 = 1 - 2 * (x * x + z * z);
    m._23 = 2 * (y * z - x * w);
    m._31 = 2 * (x * z - y * w);
    m._32 = 2 * (y * z + x * w);
    m._33 = 1 - 2 * (x * x + y * y);
}

// A rotation matrix of type `T`: the identity with the rotation written in.
//
// - $T: the matrix type.
// - q: the rotation, expected to be a unit quaternion.

// The rotation matrix of a unit quaternion as a new matrix of type `T` (`Matrix3` or `Matrix4`, which has an identity translation).
//
// ```jai
// q: Quaternion;
// set_from_axis_and_angle(*q, xyz(0, 0, 1), PI / 2);
// m := rotation_matrix(Matrix4, q);
// assert(m._44 == 1 && m._14 == 0);
// assert(abs((m * xyzw(1, 0, 0, 1)).y - 1) < 0.0001);
// ```
// Sources: [@beattiecameron/gltf_parser, module.jai:1461], [@carterhall/ender, main.jai:244], [@sjbarras/gltf_parser, module.jai:1552]
rotation_matrix :: ($T: Type, q: Quaternion) -> T {
    m := identity_of(T);
    set_rotation(*m, q);
    return m;
}

// The quaternion for the rotation in the upper-left 3x3 of `m`. The matrix is expected to be a pure
// rotation.
//
// - m: the matrix to read.

// Extracts a unit quaternion from the 3x3 part of a rotation matrix. The matrix must be a pure rotation (orthonormal, determinant 1); a scale or a reflection gives a meaningless result. The sign of the quaternion is not determined (`q` and `-q` are the same rotation).
//
// ```jai
// q: Quaternion;
// set_from_axis_and_angle(*q, xyz(1, 0, 0), 0.5);
// back := get_rotation(rotation_matrix(Matrix3, q));
// assert(abs(dot_product(q, back)) > 0.9999);
// ```
// Sources: [@irvingwash/metal, modules/More_Math/module.jai:226], [@breush/lava-jai, modules/Chamber/linear-algebra/mat.jai:51], [@4iwen/voxerra, engine/math/transform.jai:90]
get_rotation :: (m: $T/interface AnyMatrix3) -> Quaternion {
    q: Quaternion;
    tr := m._11 + m._22 + m._33;

    if tr > 0 {
        s := 2 * sqrt(tr + 1);

        q.w = s / 4;
        q.x = (m._32 - m._23) / s;
        q.y = (m._13 - m._31) / s;
        q.z = (m._21 - m._12) / s;
    } else if m._11 > m._22 && m._11 > m._33 {
        s := 2 * sqrt(1 + m._11 - m._22 - m._33);

        q.x = s / 4;
        q.y = (m._12 + m._21) / s;
        q.z = (m._13 + m._31) / s;
        q.w = (m._32 - m._23) / s;
    } else if m._22 > m._33 {
        s := 2 * sqrt(1 + m._22 - m._11 - m._33);

        q.y = s / 4;
        q.x = (m._12 + m._21) / s;
        q.z = (m._23 + m._32) / s;
        q.w = (m._13 - m._31) / s;
    } else {
        s := 2 * sqrt(1 + m._33 - m._11 - m._22);

        q.z = s / 4;
        q.x = (m._13 + m._31) / s;
        q.y = (m._23 + m._32) / s;
        q.w = (m._21 - m._12) / s;
    }

    return q;
}

// Builds two unit axes perpendicular to `x_axis` and to each other. Picks a reference axis itself.
//
// - x_axis: the first axis of the basis.

// Returns two unit vectors `(y_axis, z_axis)` that together with `x_axis` (which need not be unit length) form a right-handed orthonormal basis, `y = z cross x`. With one argument a helper direction is picked automatically; with `approximate_axis` the `z` axis is made perpendicular to `x_axis` and that direction. If the helper is parallel to `x_axis` another one is substituted.
//
// ```jai
// y, z := make_an_orthonormal_basis(xyz(1, 0, 0));
// assert(abs(dot(y, z)) < 0.0001 && abs(dot(y, xyz(1, 0, 0))) < 0.0001);
// assert(abs(length(y) - 1) < 0.0001 && abs(length(z) - 1) < 0.0001);
// ```
// Sources: [@jai-toolbox/geometry, module.jai:744]
make_an_orthonormal_basis :: (x_axis: Vector3) -> (y_axis: Vector3, z_axis: Vector3) {
    approximate := Vector3.{ 0, 0, 1 };
    NEARLY_ALONG_Z :: 0.9;

    if abs(x_axis.z) > NEARLY_ALONG_Z approximate = .{ 0, 1, 0 };
    return make_an_orthonormal_basis(x_axis, approximate);
}

// Builds two unit axes perpendicular to `x_axis` and to each other. The returned z axis is
// perpendicular to `approximate_axis` too, so that axis steers which way the basis points.
//
// - x_axis: the first axis of the basis.
// - approximate_axis: a rough direction for the y axis. If parallel to `x_axis`, another reference
//   is used.

// Returns two unit vectors `(y_axis, z_axis)` that together with `x_axis` (which need not be unit length) form a right-handed orthonormal basis, `y = z cross x`. With one argument a helper direction is picked automatically; with `approximate_axis` the `z` axis is made perpendicular to `x_axis` and that direction. If the helper is parallel to `x_axis` another one is substituted.
//
// ```jai
// y, z := make_an_orthonormal_basis(xyz(1, 0, 0));
// assert(abs(dot(y, z)) < 0.0001 && abs(dot(y, xyz(1, 0, 0))) < 0.0001);
// assert(abs(length(y) - 1) < 0.0001 && abs(length(z) - 1) < 0.0001);
// ```
// Sources: [@jai-toolbox/geometry, module.jai:744]
make_an_orthonormal_basis :: (x_axis: Vector3, approximate_axis: Vector3) -> (y_axis: Vector3, z_axis: Vector3) {
    x := unit_vector(x_axis);
    z := unit_vector(cross(x, approximate_axis));

    if length_squared(z) == 0 {
        a := Vector3.{ 1, 0, 0 };
        NEARLY_ALONG_X :: 0.9;

        if abs(x.x) > NEARLY_ALONG_X a = .{ 0, 1, 0 };
        z = unit_vector(cross(x, a));
    }

    return cross(z, x), z;
}
