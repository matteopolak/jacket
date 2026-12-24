// Quaternion operators and rotation functions.

// ---- Operators ----

// The composition of two rotations: `a * b` rotates by `b`, then by `a`.
//
// ```jai
// q := rotation_z(Quat, 0.25) * rotation_z(Quat, 0.5);
// assert(approx_equal(q, rotation_z(Quat, 0.75), 1.0e-6));
// ```
operator * :: inline (a: $A/Quat_Of, b: $B/Quat_Of) -> A #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "*", numeric = false);
} {
    return .{
        a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
        a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
        a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
        a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
    };
}

// The vector `v` rotated by the unit quaternion `q`. Takes a `Vec3` or `Vec3A` and gives the same;
// an untyped literal is a `Vec3` of the quaternion's element type.
//
// ```jai
// q := rotation_y(Quat, 1.5707964);
// assert(approx_equal(q * Vec3.Z, Vec3.X, 1.0e-6));
// assert(approx_equal(q * .{ 0, 0, 1 }, Vec3.X, 1.0e-6));
// ```
operator * :: inline (q: $Q/Quat_Of, v: $V/Vec) -> V #modify {
    if V == void V = float_vector_type(3, element_of(Q));

    if lane_count(V) != 3 || element_of(V) != element_of(Q) {
        return false, tprint("Linear: a % rotates a 3-element vector of %, not %", short_name(Q), element_of(Q), short_name(V));
    }

    return true, "";
} {
    // v + 2w (u x v) + 2 u x (u x v), with u the vector part.
    u := V.{ q.x, q.y, q.z };
    t := cross(u, v) * 2;
    return v + t * q.w + cross(u, t);
}

// Every element times the scalar `s`, on either side. Not a rotation; used when blending.
//
// ```jai
// assert(Quat.IDENTITY * 2 == Quat.{ 0, 0, 0, 2 });
// ```
operator * :: inline (q: $Q/Quat_Of, s: Q.T) -> Q #symmetric {
    return .{ q.x * s, q.y * s, q.z * s, q.w * s };
}

// Every element divided by the scalar `s`.
//
// ```jai
// assert(Quat.{ 0, 0, 0, 2 } / 2 == Quat.IDENTITY);
// ```
operator / :: inline (q: $Q/Quat_Of, s: Q.T) -> Q {
    return .{ q.x / s, q.y / s, q.z / s, q.w / s };
}

// The elementwise sum. Not a rotation; used when blending.
//
// ```jai
// assert(Quat.IDENTITY + Quat.IDENTITY == Quat.{ 0, 0, 0, 2 });
// ```
operator + :: inline (a: $A/Quat_Of, b: $B/Quat_Of) -> A #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "+", numeric = false);
} {
    return .{ a.x + b.x, a.y + b.y, a.z + b.z, a.w + b.w };
}

// The elementwise difference.
//
// ```jai
// assert(Quat.IDENTITY - Quat.IDENTITY == Quat.{ 0, 0, 0, 0 });
// ```
operator - :: inline (a: $A/Quat_Of, b: $B/Quat_Of) -> A #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "-", numeric = false);
} {
    return .{ a.x - b.x, a.y - b.y, a.z - b.z, a.w - b.w };
}

// Every element negated: the same rotation, from the other side of the 4D sphere.
//
// ```jai
// q := rotation_x(Quat, 0.5);
// assert(approx_equal((-q) * Vec3.Y, q * Vec3.Y, 1.0e-6));
// ```
operator - :: inline (q: $Q/Quat_Of) -> Q {
    return .{ -q.x, -q.y, -q.z, -q.w };
}

// True when every element is equal. `q` and `-q` are the same rotation but not equal; compare
// rotations with [angle_between].
//
// ```jai
// assert(Quat.IDENTITY == Quat.{ 0, 0, 0, 1 });
// ```
operator == :: inline (a: $A/Quat_Of, b: $B/Quat_Of) -> bool #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "==", numeric = false);
} {
    return a.x == b.x && a.y == b.y && a.z == b.z && a.w == b.w;
}

// ---- Rotation functions ----

// The four-element dot product; for unit quaternions, the cosine of half the angle between them.
//
// ```jai
// assert(dot(Quat.IDENTITY, Quat.IDENTITY) == 1);
// ```
dot :: inline (a: $Q/Quat_Of, b: Q) -> Q.T {
    return a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w;
}

// The squared length.
//
// ```jai
// assert(length_squared(Quat.{ 0, 0, 0, 2 }) == 4);
// ```
length_squared :: inline (q: $Q/Quat_Of) -> Q.T {
    return dot(q, q);
}

// The length; 1 for a rotation.
//
// ```jai
// assert(length(rotation_x(Quat, 1)) > 0.99999);
// ```
length :: inline (q: $Q/Quat_Of) -> Q.T {
    return Math.sqrt(dot(q, q));
}

// `q` scaled to length 1. Rounding drifts after many multiplications; normalize now and then.
//
// ```jai
// assert(normalize(Quat.{ 0, 0, 0, 2 }) == Quat.IDENTITY);
// ```
normalize :: inline (q: $Q/Quat_Of) -> Q {
    return q * (1 / length(q));
}

// `q` scaled to length 1, or `fallback` when `q` is zero or not finite, such as the all-zero
// quaternion that a zeroed struct holds.
//
// ```jai
// zero := Quat.{ 0, 0, 0, 0 };
// assert(normalize_or(zero, Quat.IDENTITY) == Quat.IDENTITY);
// assert(normalize_or(Quat.{ 0, 0, 0, 2 }, rotation_x(Quat, 1)) == Quat.IDENTITY);
// ```
normalize_or :: inline (q: $Q/Quat_Of, fallback: Q) -> Q {
    reciprocal := 1 / length(q);
    if reciprocal > 0 && scalar_is_finite(reciprocal) return q * reciprocal;
    return fallback;
}

// Whether `q` has length 1, within `2.0e-4` on the squared length.
//
// ```jai
// assert(is_normalized(rotation_z(Quat, 2)) && !is_normalized(Quat.{ 0, 0, 0, 2 }));
// ```
is_normalized :: inline (q: $Q/Quat_Of) -> bool {
    return scalar_abs(length_squared(q) - 1) <= 2.0e-4;
}

// `(-x, -y, -z, w)`: the inverse rotation of a unit quaternion.
//
// ```jai
// q := rotation_x(Quat, 0.5);
// assert(approx_equal(q * conjugate(q), Quat.IDENTITY, 1.0e-6));
// ```
conjugate :: inline (q: $Q/Quat_Of) -> Q {
    return .{ -q.x, -q.y, -q.z, q.w };
}

// The inverse, so `q * inverse(q)` is the identity, for any nonzero `q`. For a unit quaternion this
// is [conjugate], which is cheaper.
//
// ```jai
// q := Quat.{ 0, 0, 0, 2 };
// assert(q * inverse(q) == Quat.IDENTITY);
// ```
inverse :: inline (q: $Q/Quat_Of) -> Q {
    return conjugate(q) / length_squared(q);
}

// Whether every element of `a` is within `epsilon` of `b`'s.
//
// ```jai
// assert(approx_equal(rotation_x(Quat, 0.0000001), Quat.IDENTITY, 1.0e-6));
// ```
approx_equal :: inline (a: $Q/Quat_Of, b: Q, epsilon: Q.T) -> bool {
    return scalar_abs(a.x - b.x) <= epsilon && scalar_abs(a.y - b.y) <= epsilon && scalar_abs(a.z - b.z) <= epsilon && scalar_abs(a.w - b.w) <= epsilon;
}

// Whether every element is finite.
//
// ```jai
// assert(is_finite(Quat.IDENTITY));
// ```
is_finite :: inline (q: $Q/Quat_Of) -> bool {
    return scalar_is_finite(q.x) && scalar_is_finite(q.y) && scalar_is_finite(q.z) && scalar_is_finite(q.w);
}

// The angle in radians, from 0 to pi, of the rotation that takes `a` to `b` (both unit).
//
// ```jai
// a := rotation_y(Quat, 0.25);
// b := rotation_y(Quat, 1.25);
// assert(approx_equal(angle_between(a, b), 1, 1.0e-5));
// ```
angle_between :: inline (a: $Q/Quat_Of, b: Q) -> Q.T {
    return 2 * Math.acos(scalar_min(scalar_abs(dot(a, b)), 1));
}

// The axis (unit length) and angle in radians, from 0 to 2 pi, of the unit quaternion `q`. The
// identity gives the X axis and 0.
//
// ```jai
// axis, angle := to_axis_angle(from_axis_angle(Quat, Vec3.Y, 0.5));
// assert(approx_equal(axis, Vec3.Y, 1.0e-6) && approx_equal(angle, 0.5, 1.0e-6));
// ```
to_axis_angle :: (q: $Q/Quat_Of) -> axis: Vec(3, Q.T), angle: Q.T {
    V :: Vec(3, Q.T);
    v := V.{ q.x, q.y, q.z };
    size := length(v);

    if size < 1.0e-8 return V.X, 0;

    return v / size, 2 * Math.atan2(size, q.w);
}

// The rotation of the rotation part of `m` (a `Mat3`, `Mat4` or `Affine3` without scale), as a
// quaternion of type `Q`.
//
// ```jai
// m := rotation_x(Mat3, 0.5) * rotation_y(Mat3, 0.25);
// q := from_mat(Quat, m);
// assert(approx_equal(from_quat(Mat3, q), m, 1.0e-6));
// ```
from_mat :: ($Q: Type, m: $M) -> Q #modify {
    if !is_quaternion(Q) return false, tprint("Linear: from_mat gives a Quat or DQuat, not %", short_name(Q));

    ok, message := is_3d_rotation_target(M, "from_mat");
    if !ok || is_quaternion(M) return false, tprint("Linear: from_mat reads a Mat3, Mat4 or Affine3, not %", short_name(M));
    if matrix_element(M) != element_of(Q) return false, tprint("Linear: from_mat(%) needs a matrix of %, not %", short_name(Q), element_of(Q), short_name(M));

    return true, "";
} {
    // mCR is column C, row R.
    #if is_affine(M) {
        c0, c1, c2 := m.basis.cols[0], m.basis.cols[1], m.basis.cols[2];
    } else {
        c0, c1, c2 := m.cols[0], m.cols[1], m.cols[2];
    }

    m00, m01, m02 := c0.x, c0.y, c0.z;
    m10, m11, m12 := c1.x, c1.y, c1.z;
    m20, m21, m22 := c2.x, c2.y, c2.z;

    // Take the square root of the largest of 4x^2, 4y^2, 4z^2, 4w^2 (from the diagonal), which
    // is never small, and the other elements from sums and differences of opposite elements.
    if m22 <= 0 {
        if m11 - m00 <= 0 {
            four_xx := 1 - m22 - (m11 - m00);
            k := 0.5 / Math.sqrt(four_xx);
            return .{ four_xx * k, (m01 + m10) * k, (m02 + m20) * k, (m12 - m21) * k };
        } else {
            four_yy := 1 - m22 + (m11 - m00);
            k := 0.5 / Math.sqrt(four_yy);
            return .{ (m01 + m10) * k, four_yy * k, (m12 + m21) * k, (m20 - m02) * k };
        }
    } else {
        if m11 + m00 <= 0 {
            four_zz := 1 + m22 - (m11 + m00);
            k := 0.5 / Math.sqrt(four_zz);
            return .{ (m02 + m20) * k, (m12 + m21) * k, four_zz * k, (m01 - m10) * k };
        } else {
            four_ww := 1 + m22 + (m11 + m00);
            k := 0.5 / Math.sqrt(four_ww);
            return .{ (m12 - m21) * k, (m20 - m02) * k, (m01 - m10) * k, four_ww * k };
        }
    }
}

// The shortest rotation that turns the unit vector `from` onto the unit vector `to`. Opposite
// vectors give a half turn about some axis perpendicular to `from`.
//
// ```jai
// q := from_rotation_arc(Quat, Vec3.X, Vec3.Y);
// assert(approx_equal(q * Vec3.X, Vec3.Y, 1.0e-6));
// ```
from_rotation_arc :: ($Q: Type, from: Vec(3, Q.T), to: Vec(3, Q.T)) -> Q #modify {
    if !is_quaternion(Q) return false, tprint("Linear: from_rotation_arc gives a Quat or DQuat, not %", short_name(Q));
    return true, "";
} {
    // The half angle's cosine and sine are in proportion to `1 + d` and `cross(from, to)`. Past a
    // quarter turn `1 + d` cancels, so both come from `from + to`, which stays exact.
    w := 1 + dot(from, to);
    c := cross(from, to);

    if w < 1 {
        sum := from + to;

        w = length_squared(sum) / 2;
        c = cross(from, sum);

        #if Q.T == float32 epsilon := EPSILON;
        else epsilon := DEPSILON;

        // Opposite up to rounding: `c` has no direction to give.
        if length_squared(c) <= 16 * epsilon * epsilon return from_axis_angle(Q, any_perpendicular(from), cast(Q.T) Math.PI64);
    }

    return normalize(Q.{ c.x, c.y, c.z, w });
}

// Spherical interpolation from `a` to `b` (both unit) at `t` in [0, 1]: constant angular speed
// along the shorter way round. Nearly equal rotations fall back to [nlerp].
//
// ```jai
// a := rotation_z(Quat, 0);
// b := rotation_z(Quat, 1);
// assert(approx_equal(slerp(a, b, 0.25), rotation_z(Quat, 0.25), 1.0e-6));
// ```
slerp :: (a: $Q/Quat_Of, b: Q, t: Q.T) -> Q {
    to := b;
    d := dot(a, b);

    // `b` and `-b` are the same rotation; going to the nearer one takes the shorter way.
    if d < 0 {
        to = -b;
        d = -d;
    }

    if d > 0.9995 return normalize(a + (to - a) * t);

    theta := Math.acos(d);
    s := Math.sin(theta);

    return (a * Math.sin((1 - t) * theta) + to * Math.sin(t * theta)) / s;
}

// Normalized linear interpolation from `a` to `b` (both unit) at `t`, the shorter way round:
// cheaper than [slerp], with the same path but uneven speed.
//
// ```jai
// q := nlerp(Quat.IDENTITY, rotation_x(Quat, 1), 0.5);
// assert(approx_equal(q, rotation_x(Quat, 0.5), 1.0e-6));
// ```
nlerp :: inline (a: $Q/Quat_Of, b: Q, t: Q.T) -> Q {
    to := ifx dot(a, b) < 0 then -b else b;
    return normalize(a + (to - a) * t);
}

// The rotation of a rotation vector: its direction is the axis and its length the angle in radians,
// so a physics step can add `angular_velocity * dt`. The zero vector gives the identity.
//
// ```jai
// q := from_scaled_axis(Quat, Vec3.{ 0, 0.5, 0 });
// assert(approx_equal(q, rotation_y(Quat, 0.5), 1.0e-6) && from_scaled_axis(Quat, Vec3.ZERO) == Quat.IDENTITY);
// ```
from_scaled_axis :: ($Q: Type, v: Vec(3, Q.T)) -> Q #modify {
    if !is_quaternion(Q) return false, tprint("Linear: from_scaled_axis gives a Quat or DQuat, not %", short_name(Q));
    return true, "";
} {
    angle := length(v);
    if angle == 0 return Q.IDENTITY;
    return from_axis_angle(Q, v / angle, angle);
}

// The rotation vector of `q`: its direction is the axis and its length the angle in radians, from
// -pi to pi, so it is the shortest vector [from_scaled_axis] turns back into `q`.
//
// ```jai
// v := to_scaled_axis(rotation_x(Quat, 0.5));
// assert(approx_equal(v, Vec3.{ 0.5, 0, 0 }, 1.0e-6));
// assert(approx_equal(to_scaled_axis(rotation_x(Quat, 5.0)), Vec3.{ 5 - TAU, 0, 0 }, 1.0e-5));
// ```
to_scaled_axis :: (q: $Q/Quat_Of) -> Vec(3, Q.T) {
    axis, angle := to_axis_angle(q);
    if angle > cast(Q.T) Math.PI64 angle -= cast(Q.T) (2 * Math.PI64);
    return axis * angle;
}

// Whether `q` is within about a sixth of a degree (0.0028 radians) of no rotation, which `q` and
// `-q` both count as.
//
// ```jai
// assert(is_near_identity(rotation_z(Quat, 0.001)) && !is_near_identity(rotation_z(Quat, 0.01)));
// assert(is_near_identity(-Quat.IDENTITY));
// ```
is_near_identity :: inline (q: $Q/Quat_Of) -> bool {
    return 2 * Math.acos(scalar_min(scalar_abs(q.w), 1)) < cast(Q.T) 0.0028471446;
}

// `a` turned toward `b` by at most `max_angle` radians, the shorter way round: a turret or a head
// that follows a target at a limited speed. Within `1.0e-4` radians of `b` it returns `b`. A
// negative `max_angle` turns away.
//
// ```jai
// a := rotation_z(Quat, 0);
// b := rotation_z(Quat, 1);
// assert(approx_equal(rotate_towards(a, b, 0.25), rotation_z(Quat, 0.25), 1.0e-6));
// assert(rotate_towards(a, b, 5) == b);
// ```
rotate_towards :: (a: $Q/Quat_Of, b: Q, max_angle: Q.T) -> Q {
    angle := angle_between(a, b);
    if angle <= 1.0e-4 return b;
    return slerp(a, b, scalar_clamp(max_angle / angle, -1, 1));
}

// The rotation about Z that turns the 2D unit vector `from` onto the 2D unit vector `to`.
//
// ```jai
// q := from_rotation_arc_2d(Quat, Vec2.X, Vec2.Y);
// assert(approx_equal(q * Vec3.X, Vec3.Y, 1.0e-6));
// ```
from_rotation_arc_2d :: ($Q: Type, from: Vec(2, Q.T), to: Vec(2, Q.T)) -> Q #modify {
    if !is_quaternion(Q) return false, tprint("Linear: from_rotation_arc_2d gives a Quat or DQuat, not %", short_name(Q));
    return true, "";
} {
    return rotation_z(Q, signed_angle(from, to));
}

// `q` as the quaternion type `To`, or as a 4-element vector `(x, y, z, w)` and back, such as for
// a vertex attribute or a shader uniform.
//
// ```jai
// q := rotation_x(DQuat, 0.5);
// assert(approx_equal(convert(Quat, q), rotation_x(Quat, 0.5), 1.0e-6));
// assert(convert(Vec4, Quat.IDENTITY) == Vec4.W);
// assert(convert(Quat, Vec4.W) == Quat.IDENTITY);
// ```
convert :: inline ($To: Type, q: $From/Quat_Of) -> To #modify {
    if is_quaternion(To) return true, "";
    if lane_count(To) == 4 && type_is_float(element_of(To)) return true, "";
    return false, tprint("Linear: convert turns a % into a quaternion or a 4-element float vector, not %", short_name(From), short_name(To));
} {
    return .{ cast(To.T) q.x, cast(To.T) q.y, cast(To.T) q.z, cast(To.T) q.w };
}

// The 4-element vector `v` as the quaternion `To` (`x`, `y`, `z`, `w` in order).
convert :: inline ($To: Type, v: $From/Vec) -> To #modify {
    if !is_quaternion(To) return false, "";
    if lane_count(From) != 4 || !type_is_float(element_of(From)) return false, tprint("Linear: convert(%, v) needs a 4-element float vector, not %", short_name(To), short_name(From));
    return true, "";
} {
    return .{ cast(To.T) v.x, cast(To.T) v.y, cast(To.T) v.z, cast(To.T) v.w };
}
