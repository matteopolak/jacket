// Matrix operators, constructors, inverses and transforms.

// ---- Operators ----

// The matrix product: `a * b` applies `b`, then `a`. Both must be the same type.
//
// ```jai
// a := translation(Mat4, Vec3.{ 1, 0, 0 });
// b := scale(Mat4, Vec3.{ 2, 2, 2 });
// assert(transform_point(a * b, Vec3.{ 1, 1, 1 }) == Vec3.{ 3, 2, 2 });
// ```
operator * :: inline (a: $A/Mat, b: $B/Mat) -> A #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "*", numeric = false);
} {
    result: A = ---;
    for 0..A.N - 1 result.cols[it] = a * b.cols[it];
    return result;
}

// The matrix applied to a column vector of its size. A `Vec3A` works with a `Mat3` and gives a
// `Vec3A`. An untyped literal is a vector of the matrix's own size and element type.
//
// ```jai
// m := rotation_z(Mat3, 1.5707964);
// assert(approx_equal(m * Vec3.X, Vec3.Y, 1.0e-6));
// assert(approx_equal(m * .{ 1, 0, 0 }, Vec3.Y, 1.0e-6));
// ```
operator * :: inline (m: $M/Mat, v: $V/Vec) -> V #modify {
    if V == void V = float_vector_type(matrix_size(M), matrix_element(M));
    return matrix_fits_vector(M, V);
} {
    result: V = ---;

    #insert #run per_lane(M.N, "result.# = m.cols[0].# * v.x + m.cols[1].# * v.y;");
    #if M.N >= 3 #insert #run per_lane(M.N, "result.# += m.cols[2].# * v.z;");
    #if M.N >= 4 #insert #run per_lane(M.N, "result.# += m.cols[3].# * v.w;");

    return result;
}

// Every element times the scalar `s`, written on either side.
//
// ```jai
// assert(Mat2.IDENTITY * 2 == diagonal(Mat2, Vec2.{ 2, 2 }));
// ```
operator * :: inline (m: $M/Mat, s: M.T) -> M #symmetric {
    result: M = ---;
    for 0..M.N - 1 result.cols[it] = m.cols[it] * s;
    return result;
}

// Every element divided by the scalar `s`.
//
// ```jai
// assert(diagonal(Mat2, Vec2.{ 2, 2 }) / 2 == Mat2.IDENTITY);
// ```
operator / :: inline (m: $M/Mat, s: M.T) -> M {
    result: M = ---;
    for 0..M.N - 1 result.cols[it] = m.cols[it] / s;
    return result;
}

// The elementwise sum.
//
// ```jai
// assert(Mat2.IDENTITY + Mat2.IDENTITY == diagonal(Mat2, Vec2.{ 2, 2 }));
// ```
operator + :: inline (a: $A/Mat, b: $B/Mat) -> A #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "+", numeric = false);
} {
    result: A = ---;
    for 0..A.N - 1 result.cols[it] = a.cols[it] + b.cols[it];
    return result;
}

// The elementwise difference.
//
// ```jai
// assert(Mat2.IDENTITY - Mat2.IDENTITY == Mat2.ZERO);
// ```
operator - :: inline (a: $A/Mat, b: $B/Mat) -> A #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "-", numeric = false);
} {
    result: A = ---;
    for 0..A.N - 1 result.cols[it] = a.cols[it] - b.cols[it];
    return result;
}

// Every element negated.
//
// ```jai
// assert(-Mat2.IDENTITY == diagonal(Mat2, Vec2.{ -1, -1 }));
// ```
operator - :: inline (m: $M/Mat) -> M {
    result: M = ---;
    for 0..M.N - 1 result.cols[it] = -m.cols[it];
    return result;
}

// True when every element is equal.
//
// ```jai
// assert(Mat3.IDENTITY == Mat3.IDENTITY && Mat3.IDENTITY != Mat3.ZERO);
// ```
operator == :: inline (a: $A/Mat, b: $B/Mat) -> bool #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "==", numeric = false);
} {
    for 0..A.N - 1 if a.cols[it] != b.cols[it] return false;
    return true;
}

// Column `i`, as a place: `m[3] = ...` replaces it and `m[3][0] = 5` sets one element.
//
// ```jai
// m: Mat4;
// m[3][0] = 5;
// assert(m.cols[3] == Vec4.{ 5, 0, 0, 1 } && m[3] == Vec4.{ 5, 0, 0, 1 });
// ```
operator *[] :: inline (m: *$M/Mat, i: int) -> *Vec(M.N, M.T, M.PADDED) {
    return *m.cols[i];
}

// ---- Building matrices ----

// A 2x2 matrix from its columns.
//
// ```jai
// m := from_cols(Vec2.{ 1, 2 }, Vec2.{ 3, 4 });
// assert(m.e[2] == 3 && row(m, 0) == Vec2.{ 1, 3 });
// ```
from_cols :: inline (x: Vec(2, $T), y: Vec(2, T)) -> Mat(2, T) {
    result: Mat(2, T) = ---;
    result.cols = .[x, y];
    return result;
}

// A 3x3 matrix from its columns.
//
// ```jai
// assert(from_cols(Vec3.X, Vec3.Y, Vec3.Z) == Mat3.IDENTITY);
// ```
from_cols :: inline (x: Vec(3, $T), y: Vec(3, T), z: Vec(3, T)) -> Mat(3, T) {
    result: Mat(3, T) = ---;
    result.cols = .[x, y, z];
    return result;
}

// A [Mat3A] from its columns.
//
// ```jai
// assert(from_cols(Vec3A.X, Vec3A.Y, Vec3A.Z) == Mat3A.IDENTITY);
// ```
from_cols :: inline (x: Vec(3, $T, true), y: Vec(3, T, true), z: Vec(3, T, true)) -> Mat(3, T, true) {
    result: Mat(3, T, true) = ---;
    result.cols = .[x, y, z];
    return result;
}

// A 4x4 matrix from its columns; for a transform the last is the translation.
//
// ```jai
// m := from_cols(Vec4.X, Vec4.Y, Vec4.Z, Vec4.{ 1, 2, 3, 1 });
// assert(m == translation(Mat4, Vec3.{ 1, 2, 3 }));
// ```
from_cols :: inline (x: Vec(4, $T), y: Vec(4, T), z: Vec(4, T), w: Vec(4, T)) -> Mat(4, T) {
    result: Mat(4, T) = ---;
    result.cols = .[x, y, z, w];
    return result;
}

// A 2x2 matrix from its rows, so the code reads like the matrix on paper.
//
// ```jai
// m := from_rows(Vec2.{ 1, 2 }, Vec2.{ 3, 4 });
// assert(m.cols[0] == Vec2.{ 1, 3 });
// ```
from_rows :: inline (x: Vec(2, $T), y: Vec(2, T)) -> Mat(2, T) {
    return transpose(from_cols(x, y));
}

// A 3x3 matrix from its rows.
//
// ```jai
// m := from_rows(Vec3.{ 1, 2, 3 }, Vec3.{ 4, 5, 6 }, Vec3.{ 7, 8, 9 });
// assert(m.cols[0] == Vec3.{ 1, 4, 7 });
// ```
from_rows :: inline (x: Vec(3, $T), y: Vec(3, T), z: Vec(3, T)) -> Mat(3, T) {
    return transpose(from_cols(x, y, z));
}

// A [Mat3A] from its rows.
//
// ```jai
// m := from_rows(Vec3A.{ 1, 2, 3 }, Vec3A.{ 4, 5, 6 }, Vec3A.{ 7, 8, 9 });
// assert(m.cols[0] == Vec3A.{ 1, 4, 7 });
// ```
from_rows :: inline (x: Vec(3, $T, true), y: Vec(3, T, true), z: Vec(3, T, true)) -> Mat(3, T, true) {
    return transpose(from_cols(x, y, z));
}

// A 4x4 matrix from its rows.
//
// ```jai
// m := from_rows(Vec4.{ 1, 0, 0, 5 }, Vec4.Y, Vec4.Z, Vec4.W);
// assert(m == translation(Mat4, Vec3.{ 5, 0, 0 }));
// ```
from_rows :: inline (x: Vec(4, $T), y: Vec(4, T), z: Vec(4, T), w: Vec(4, T)) -> Mat(4, T) {
    return transpose(from_cols(x, y, z, w));
}

// A matrix with `v` on the diagonal and zero elsewhere.
//
// ```jai
// m := diagonal(Mat3, Vec3.{ 1, 2, 3 });
// assert(m * Vec3.ONE == Vec3.{ 1, 2, 3 });
// ```
diagonal :: inline ($M: Type, v: Vec(M.N, M.T)) -> M #modify {
    return is_matrix_type(M);
} {
    result := M.ZERO;
    for 0..M.N - 1 result.cols[it].e[it] = v.e[it];
    return result;
}

// Row `i`.
//
// ```jai
// m := translation(Mat4, Vec3.{ 7, 8, 9 });
// assert(row(m, 0) == Vec4.{ 1, 0, 0, 7 });
// ```
row :: inline (m: $M/Mat, i: int) -> Vec(M.N, M.T) {
    result: Vec(M.N, M.T) = ---;
    for 0..M.N - 1 result.e[it] = m.cols[it].e[i];
    return result;
}

// Rows and columns swapped. The transpose of a rotation is its inverse.
//
// ```jai
// m := from_cols(Vec2.{ 1, 2 }, Vec2.{ 3, 4 });
// assert(transpose(m) == from_cols(Vec2.{ 1, 3 }, Vec2.{ 2, 4 }));
// ```
transpose :: inline (m: $M/Mat) -> M {
    result: M = ---;
    for c: 0..M.N - 1 for r : 0..M.N - 1 result.cols[c].e[r] = m.cols[r].e[c];
    return result;
}

// The determinant: how much the matrix scales area or volume, negative when it mirrors.
//
// ```jai
// assert(determinant(scale(Mat3, Vec3.{ 2, 3, 4 })) == 24);
// ```
determinant :: (m: $M/Mat) -> M.T {
    #if M.N == 2 {
        return m.cols[0].x * m.cols[1].y - m.cols[1].x * m.cols[0].y;
    } else #if M.N == 3 {
        return dot(m.cols[2], cross(m.cols[0], m.cols[1]));
    } else {
        _, det := four_by_four_adjugate(m, determinant_only = true);
        return det;
    }
}

// The inverse, so `inverse(m) * m` is the identity, and whether there is one. A matrix with a zero
// determinant, or whose inverse overflows, has none: `ok` is false and the result is all zero.
//
// ```jai
// m := translation(Mat4, Vec3.{ 1, 2, 3 }) * scale(Mat4, Vec3.{ 2, 2, 2 });
// inv, ok := inverse(m);
// assert(ok && approx_equal(inv * m, Mat4.IDENTITY, 1.0e-6));
// _, singular_ok := inverse(Mat4.ZERO);
// assert(!singular_ok);
// ```
inverse :: (m: $M/Mat) -> M, ok: bool {
    result: M = ---;
    det: M.T = ---;

    #if M.N == 2 {
        det = determinant(m);
        result.cols[0] = .{ m.cols[1].y, -m.cols[0].y };
        result.cols[1] = .{ -m.cols[1].x, m.cols[0].x };
    } else #if M.N == 3 {
        // The rows of the inverse are the cross products of pairs of columns.
        r0 := cross(m.cols[1], m.cols[2]);
        r1 := cross(m.cols[2], m.cols[0]);
        r2 := cross(m.cols[0], m.cols[1]);

        det = dot(m.cols[2], r2);
        result = transpose(from_cols(r0, r1, r2));
    } else {
        result, det = four_by_four_adjugate(m);
    }

    if det == 0 return M.ZERO, false;

    result = result * (1 / det);
    if !is_finite(result) return M.ZERO, false;

    return result, true;
}

// Whether every element of `a` is within `epsilon` of `b`'s.
//
// ```jai
// assert(approx_equal(rotation_z(Mat3, 0.0000001), Mat3.IDENTITY, 1.0e-6));
// ```
approx_equal :: inline (a: $M/Mat, b: M, epsilon: M.T) -> bool {
    for 0..M.N - 1 if !approx_equal(a.cols[it], b.cols[it], epsilon) return false;
    return true;
}

// Whether every element is finite.
//
// ```jai
// assert(is_finite(Mat4.IDENTITY));
// ```
is_finite :: inline (m: $M/Mat) -> bool {
    for 0..M.N - 1 if !is_finite(m.cols[it]) return false;
    return true;
}

// `m` as the matrix type `To`: elements cast to its float type, and a smaller matrix taken from
// the top-left corner or a larger one filled out with the identity. `convert(Mat3, view)` is the
// rotation and scale of a 4x4 transform.
//
// ```jai
// m4 := translation(Mat4, Vec3.{ 1, 2, 3 }) * rotation_z(Mat4, 0.5);
// assert(convert(Mat3, m4) == rotation_z(Mat3, 0.5));
// assert(convert(Mat4, Mat3.IDENTITY) == Mat4.IDENTITY);
// assert(convert(DMat2, Mat2.IDENTITY) == DMat2.IDENTITY);
// ```
convert :: ($To: Type, m: $From/Mat) -> To #modify {
    return is_matrix_type(To);
} {
    result: To;

    for c: 0..scalar_min(To.N, From.N) - 1 {
        for r: 0..scalar_min(To.N, From.N) - 1 result.cols[c].e[r] = cast(To.T) m.cols[c].e[r];
    }

    return result;
}

// ---- Transforms ----

// A translation by `offset`: a `Mat4` or `Affine3` from a 3-element offset, or a `Mat3` or
// `Affine2` (2D transforms) from a 2-element one.
//
// ```jai
// m := translation(Mat4, Vec3.{ 1, 2, 3 });
// assert(transform_point(m, Vec3.ZERO) == Vec3.{ 1, 2, 3 });
// assert(transform_point(translation(Mat3, Vec2.{ 4, 5 }), Vec2.ZERO) == Vec2.{ 4, 5 });
// ```
translation :: inline ($M: Type, offset: $V/Vec) -> M #modify {
    if !is_affine(M) {
        ok, message := is_matrix_type(M);
        if !ok return false, tprint("Linear: translation gives a matrix or affine transform, not %", short_name(M));
    }

    return matrix_takes_point(M, V, "translation");
} {
    result: M;

    #if is_affine(M) {
        #insert #run per_lane(M.D, "result.origin.# = offset.#;");
    } else {
        #insert #run per_lane(M.N - 1, "result.cols[M.N - 1].# = offset.#;");
    }

    return result;
}

// A scale by `factors` along the axes. With as many factors as the matrix has rows it scales
// every row; with one fewer it is a homogeneous transform (`scale(Mat4, Vec3)`, or
// `scale(Mat3, Vec2)` in 2D) that leaves the last row alone.
//
// ```jai
// assert(scale(Mat3, Vec3.{ 2, 3, 4 }) * Vec3.ONE == Vec3.{ 2, 3, 4 });
// assert(transform_point(scale(Mat4, Vec3.{ 2, 2, 2 }), Vec3.{ 1, 2, 3 }) == Vec3.{ 2, 4, 6 });
// assert(transform_point(scale(Mat3, Vec2.{ 2, 3 }), Vec2.ONE) == Vec2.{ 2, 3 });
// ```
scale :: inline ($M: Type, factors: $V/Vec) -> M #modify {
    if is_affine(M) return matrix_takes_point(M, V, "scale");
    ok, message := is_matrix_type(M);
    if !ok return false, tprint("Linear: scale gives a matrix or affine transform, not %", short_name(M));
    return matrix_takes_scale(M, V);
} {
    result: M;

    #if is_affine(M) {
        for 0..V.N - 1 result.basis.cols[it].e[it] = factors.e[it];
    } else {
        for 0..V.N - 1 result.cols[it].e[it] = factors.e[it];
    }

    return result;
}

// The same scale along every axis: `scale(Mat4, 2.0)` and `scale(Affine3, 2.0)` are
// `scale(Mat4, Vec3.{ 2, 2, 2 })` and `scale(Affine3, Vec3.{ 2, 2, 2 })`. For a `Mat4` or an
// `Affine`; a `Mat2` or `Mat3` takes a vector, since `Mat3` could mean a 3D scale or a 2D transform.
//
// ```jai
// assert(transform_point(scale(Mat4, 2.0), Vec3.{ 1, 2, 3 }) == Vec3.{ 2, 4, 6 });
// assert(transform_point(scale(Affine2, 3.0), Vec2.ONE) == Vec2.{ 3, 3 });
// ```
scale :: inline ($M: Type, factor: M.T) -> M #modify {
    return is_uniform_scale_target(M);
} {
    #if is_affine(M) {
        return scale(M, splat(Vec(affine_size(M), M.T), factor));
    } else {
        return scale(M, splat(Vec(3, M.T), factor));
    }
}

// A rotation by `angle` radians about the X axis, counterclockwise looking from +X toward the
// origin. For `Mat3`, `Mat4`, `Quat`, `DQuat` and `Affine3`.
//
// ```jai
// m := rotation_x(Mat3, 1.5707964);
// assert(approx_equal(m * Vec3.Y, Vec3.Z, 1.0e-6));
// ```
rotation_x :: inline ($M: Type, angle: M.T) -> M #modify {
    return is_3d_rotation_target(M, "rotation_x");
} {
    #if is_quaternion(M) {
        s, c := Math.sin(angle * 0.5), Math.cos(angle * 0.5);
        return .{ s, 0, 0, c };
    } else {
        s, c := Math.sin(angle), Math.cos(angle);
        return with_rotation(M, .{ 1, 0, 0 }, .{ 0, c, s }, .{ 0, -s, c });
    }
}

// A rotation by `angle` radians about the Y axis, counterclockwise looking from +Y.
//
// ```jai
// m := rotation_y(Mat3, 1.5707964);
// assert(approx_equal(m * Vec3.Z, Vec3.X, 1.0e-6));
// ```
rotation_y :: inline ($M: Type, angle: M.T) -> M #modify {
    return is_3d_rotation_target(M, "rotation_y");
} {
    #if is_quaternion(M) {
        s, c := Math.sin(angle * 0.5), Math.cos(angle * 0.5);
        return .{ 0, s, 0, c };
    } else {
        s, c := Math.sin(angle), Math.cos(angle);
        return with_rotation(M, .{ c, 0, -s }, .{ 0, 1, 0 }, .{ s, 0, c });
    }
}

// A rotation by `angle` radians about the Z axis, counterclockwise looking from +Z: in a 2D
// transform (`Mat3` with `Vec2` points) it is the 2D rotation.
//
// ```jai
// m := rotation_z(Mat3, 1.5707964);
// assert(approx_equal(m * Vec3.X, Vec3.Y, 1.0e-6));
// ```
rotation_z :: inline ($M: Type, angle: M.T) -> M #modify {
    return is_3d_rotation_target(M, "rotation_z");
} {
    #if is_quaternion(M) {
        s, c := Math.sin(angle * 0.5), Math.cos(angle * 0.5);
        return .{ 0, 0, s, c };
    } else {
        s, c := Math.sin(angle), Math.cos(angle);
        return with_rotation(M, .{ c, s, 0 }, .{ -s, c, 0 }, .{ 0, 0, 1 });
    }
}

// A 2D rotation by `angle` radians counterclockwise, for `Mat2`, `Mat3` (the same as
// [rotation_z]) and `Affine2`.
//
// ```jai
// assert(approx_equal(rotation(Mat2, 1.5707964) * Vec2.X, Vec2.Y, 1.0e-6));
// ```
rotation :: inline ($M: Type, angle: M.T) -> M #modify {
    return is_2d_rotation_target(M);
} {
    s, c := Math.sin(angle), Math.cos(angle);

    #if is_affine(M) {
        result: M;
        result.basis = from_cols(Vec(2, M.T).{ c, s }, Vec(2, M.T).{ -s, c });
        return result;
    } else {
        result: M;
        result.cols[0].x, result.cols[0].y = c, s;
        result.cols[1].x, result.cols[1].y = -s, c;
        return result;
    }
}

// A rotation by `angle` radians about the unit vector `axis`, counterclockwise looking from the
// tip of `axis` toward the origin. For `Mat3`, `Mat4`, `Quat`, `DQuat` and `Affine3`.
//
// ```jai
// m := from_axis_angle(Mat3, Vec3.Z, 1.5707964);
// assert(approx_equal(m, rotation_z(Mat3, 1.5707964), 1.0e-6));
// ```
from_axis_angle :: inline ($M: Type, axis: Vec(3, M.T), angle: M.T) -> M #modify {
    return is_3d_rotation_target(M, "from_axis_angle");
} {
    #if is_quaternion(M) {
        s, c := Math.sin(angle * 0.5), Math.cos(angle * 0.5);
        return .{ axis.x * s, axis.y * s, axis.z * s, c };
    } else {
        s, c := Math.sin(angle), Math.cos(angle);
        t := 1 - c;
        x, y, z := axis.x, axis.y, axis.z;

        return with_rotation(M,
            .{ t * x * x + c, t * x * y + s * z, t * x * z - s * y },
            .{ t * x * y - s * z, t * y * y + c, t * y * z + s * x },
            .{ t * x * z + s * y, t * y * z - s * x, t * z * z + c });
    }
}

// The rotation of the unit quaternion `q` as a `Mat3`, `Mat4` or `Affine3`.
//
// ```jai
// q := rotation_y(Quat, 0.5);
// assert(approx_equal(from_quat(Mat3, q), rotation_y(Mat3, 0.5), 1.0e-6));
// ```
from_quat :: inline ($M: Type, q: Quat_Of(M.T)) -> M #modify {
    if is_quaternion(M) return false, "Linear: from_quat builds a Mat3, Mat4 or Affine3; a quaternion is already one";
    return is_3d_rotation_target(M, "from_quat");
} {
    x2, y2, z2 := q.x + q.x, q.y + q.y, q.z + q.z;
    x_x, x_y, x_z := q.x * x2, q.x * y2, q.x * z2;
    y_y, y_z, z_z := q.y * y2, q.y * z2, q.z * z2;
    w_x, w_y, w_z := q.w * x2, q.w * y2, q.w * z2;

    return with_rotation(M,
        .{ 1 - (y_y + z_z), x_y + w_z, x_z - w_y },
        .{ x_y - w_z, 1 - (x_x + z_z), y_z + w_x },
        .{ x_z + w_y, y_z - w_x, 1 - (x_x + y_y) });
}

// The rotation of three angles in radians, applied in `order` (see [Euler_Order]), as a `Mat3`,
// `Mat4`, `Quat`, `DQuat` or `Affine3`.
//
// ```jai
// m := from_euler(Mat3, .YXZ, 0.3, 0.2, 0.1);
// expected := rotation_y(Mat3, 0.3) * rotation_x(Mat3, 0.2) * rotation_z(Mat3, 0.1);
// assert(approx_equal(m, expected, 1.0e-6));
// ```
from_euler :: inline ($M: Type, order: Euler_Order, a: M.T, b: M.T, c: M.T) -> M #modify {
    return is_3d_rotation_target(M, "from_euler");
} {
    Q :: Quat_Of(M.T);
    first, second, third := euler_axes(order);
    q := axis_rotation(Q, first, a) * axis_rotation(Q, second, b) * axis_rotation(Q, third, c);

    #if is_quaternion(M) return q;
    else return from_quat(M, q);
}

// The three angles in radians that [from_euler] with `order` turns back into this rotation. For
// a `Mat3`, `Mat4` or `Affine3` with no scale, or a unit quaternion. The middle angle is in
// [-pi/2, pi/2]; within rounding of +-pi/2 (gimbal lock) the third angle is 0 and the first takes
// the whole turn.
//
// ```jai
// a, b, c := to_euler(from_euler(Quat, .ZYX, 0.3, -0.2, 0.1), .ZYX);
// assert(approx_equal(a, 0.3, 1.0e-5) && approx_equal(b, -0.2, 1.0e-5) && approx_equal(c, 0.1, 1.0e-5));
// ```
to_euler :: (m: $M, order: Euler_Order) -> M.T, M.T, M.T #modify {
    return is_3d_rotation_target(M, "to_euler");
} {
    T :: M.T;
    rot: Mat(3, T) = ---;

    #if is_quaternion(M) rot = from_quat(Mat(3, T), m);
    else #if is_affine(M) rot = convert(Mat(3, T), m.basis);
    else rot = convert(Mat(3, T), m);

    i, j, k := euler_axes(order);
    sign: T = ifx (j - i + 3) % 3 == 1 then 1 else -1;

    // Element (row r, column c).
    at :: (rot: Mat(3, T), r: int, c: int) -> T #expand {
        return rot.cols[c].e[r];
    }

    sine := sign * at(rot, i, k);
    cosine := Math.sqrt(at(rot, i, i) * at(rot, i, i) + at(rot, i, j) * at(rot, i, j));
    b := Math.atan2(sine, cosine);
    a, c: T = ---;

    #if T == float32 epsilon := EPSILON;
    else epsilon := DEPSILON;

    if cosine > 16 * epsilon {
        a = Math.atan2(-sign * at(rot, j, k), at(rot, k, k));

        // Near the pole `a` is poorly fixed, so `c` is read from what is left of the rotation once
        // that `a` is undone, which makes up for it.
        sin_a := sign * Math.sin(a);
        cos_a := Math.cos(a);

        c = Math.atan2(sign * (cos_a * at(rot, j, i) + sin_a * at(rot, k, i)), cos_a * at(rot, j, j) + sin_a * at(rot, k, j));
    } else {
        a = Math.atan2(sign * at(rot, k, j), at(rot, j, j));
        c = 0;
    }

    return a, b, c;
}

// `m` applied to the point `p`: rotated, scaled and translated. For a `Mat4` with a 3-element
// point or a `Mat3` with a 2-element one; the last row is taken to be `0 ... 0 1` (use
// [project_point] for a projection).
//
// ```jai
// m := translation(Mat4, Vec3.{ 0, 0, 5 });
// assert(transform_point(m, Vec3.{ 1, 0, 0 }) == Vec3.{ 1, 0, 5 });
// ```
transform_point :: inline (m: $M/Mat, p: $V/Vec) -> V #modify {
    if V == void V = point_vector_type(M);
    return matrix_takes_point(M, V, "transform_point");
} {
    result: V = ---;
    #insert #run per_lane(M.N - 1, "result.# = m.cols[0].# * p.x + m.cols[1].# * p.y + m.cols[M.N - 1].#;");
    #if M.N == 4 #insert #run per_lane(3, "result.# += m.cols[2].# * p.z;");
    return result;
}

// `m` applied to the direction `v`: rotated and scaled but not translated.
//
// ```jai
// m := translation(Mat4, Vec3.{ 0, 0, 5 });
// assert(transform_vector(m, Vec3.{ 1, 0, 0 }) == Vec3.{ 1, 0, 0 });
// ```
transform_vector :: inline (m: $M/Mat, v: $V/Vec) -> V #modify {
    if V == void V = point_vector_type(M);
    return matrix_takes_point(M, V, "transform_vector");
} {
    result: V = ---;
    #insert #run per_lane(M.N - 1, "result.# = m.cols[0].# * v.x + m.cols[1].# * v.y;");
    #if M.N == 4 #insert #run per_lane(3, "result.# += m.cols[2].# * v.z;");
    return result;
}

// `m` applied to the point `p` followed by the divide by `w`: a world position through a
// view-projection matrix lands in normalized device coordinates.
//
// ```jai
// proj := perspective_rh_zo(Mat4, 1.5707964, 1, 1, 100);
// ndc := project_point(proj, Vec3.{ 0, 0, -1 });
// assert(approx_equal(ndc.z, 0, 1.0e-6));
// ```
project_point :: inline (m: $M/Mat, p: $V/Vec) -> V #modify {
    if V == void V = point_vector_type(M);
    return matrix_takes_point(M, V, "project_point");
} {
    full := m * extend(convert(Vec(M.N - 1, M.T), p), 1);
    return convert(V, truncate(full) * (1 / full.e[M.N - 1]));
}

// The matrix that scales by `scale`, then rotates by `rotation`, then translates by
// `translation`: the usual way to place an object. For `Mat4` and `Affine3`.
//
// ```jai
// m := from_scale_rotation_translation(Mat4, Vec3.{ 2, 2, 2 }, Quat.IDENTITY, Vec3.{ 0, 1, 0 });
// assert(transform_point(m, Vec3.X) == Vec3.{ 2, 1, 0 });
// ```
from_scale_rotation_translation :: inline ($M: Type, scale: Vec(3, M.T), rotation: Quat_Of(M.T), translation: Vec(3, M.T)) -> M #modify {
    return is_placement_target(M, "from_scale_rotation_translation");
} {
    r := from_quat(Mat(3, M.T), rotation);

    #if is_affine(M) {
        result: M = ---;
        result.basis = convert(type_of(result.basis), from_cols(r.cols[0] * scale.x, r.cols[1] * scale.y, r.cols[2] * scale.z));
        result.origin = convert(type_of(result.origin), translation);
        return result;
    } else {
        return from_cols(extend(r.cols[0] * scale.x, 0), extend(r.cols[1] * scale.y, 0), extend(r.cols[2] * scale.z, 0), extend(translation, 1));
    }
}

// [from_scale_rotation_translation] with the same `scale` along every axis.
//
// ```jai
// m := from_scale_rotation_translation(Mat4, 2.0, Quat.IDENTITY, Vec3.{ 0, 1, 0 });
// assert(transform_point(m, Vec3.X) == Vec3.{ 2, 1, 0 });
// ```
from_scale_rotation_translation :: inline ($M: Type, scale: M.T, rotation: Quat_Of(M.T), translation: Vec(3, M.T)) -> M #modify {
    return is_placement_target(M, "from_scale_rotation_translation");
} {
    return from_scale_rotation_translation(M, splat(Vec(3, M.T), scale), rotation, translation);
}

// The scale, rotation and translation that [from_scale_rotation_translation] combines, from a
// `Mat4` (with a `0 0 0 1` bottom row) or `Affine3` without shear. A mirroring matrix gets a
// negative X scale.
//
// ```jai
// m := from_scale_rotation_translation(Mat4, Vec3.{ 1, 2, 3 }, rotation_z(Quat, 0.5), Vec3.{ 4, 5, 6 });
// s, r, t := to_scale_rotation_translation(m);
// assert(approx_equal(s, Vec3.{ 1, 2, 3 }, 1.0e-5) && approx_equal(t, Vec3.{ 4, 5, 6 }, 1.0e-6));
// assert(approx_equal(r, rotation_z(Quat, 0.5), 1.0e-6));
// ```
to_scale_rotation_translation :: (m: $M) -> scale: Vec(3, M.T), rotation: Quat_Of(M.T), translation: Vec(3, M.T) #modify {
    return is_placement_target(M, "to_scale_rotation_translation");
} {
    basis: Mat(3, M.T) = ---;
    translation: Vec(3, M.T) = ---;

    #if is_affine(M) {
        basis, translation = convert(Mat(3, M.T), m.basis), convert(Vec(3, M.T), m.origin);
    } else {
        basis, translation = convert(Mat(3, M.T), m), truncate(m.cols[3]);
    }

    det := determinant(basis);
    scale := Vec(3, M.T).{ length(basis.cols[0]) * ifx det < 0 then -1 else 1, length(basis.cols[1]), length(basis.cols[2]) };
    rotation := from_mat(Quat_Of(M.T), from_cols(basis.cols[0] / scale.x, basis.cols[1] / scale.y, basis.cols[2] / scale.z));

    return scale, rotation, translation;
}

// The matrix that rotates by `rotation`, then translates by `translation`: a placement without
// scale. For `Mat4` and `Affine3`.
//
// ```jai
// m := from_rotation_translation(Mat4, rotation_z(Quat, 1.5707964), Vec3.{ 1, 2, 3 });
// assert(approx_equal(transform_point(m, Vec3.X), Vec3.{ 1, 3, 3 }, 1.0e-6));
// ```
from_rotation_translation :: inline ($M: Type, rotation: Quat_Of(M.T), translation: Vec(3, M.T)) -> M #modify {
    return is_placement_target(M, "from_rotation_translation");
} {
    return from_scale_rotation_translation(M, cast(M.T) 1, rotation, translation);
}

// The 2D transform that scales by `scale`, then rotates by `angle` radians counterclockwise, then
// translates by `translation`: the placement of a sprite. For a `Mat3` (with `Vec2` points) and an
// `Affine2`; [to_scale_angle_translation] reads the three back.
//
// ```jai
// m := from_scale_angle_translation(Mat3, Vec2.{ 2, 2 }, 1.5707964, Vec2.{ 1, 0 });
// assert(approx_equal(transform_point(m, Vec2.X), Vec2.{ 1, 2 }, 1.0e-6));
// ```
from_scale_angle_translation :: inline ($M: Type, scale: Vec(2, M.T), angle: M.T, translation: Vec(2, M.T)) -> M #modify {
    return is_2d_transform_target(M, "from_scale_angle_translation");
} {
    s, c := Math.sin(angle), Math.cos(angle);
    result: M;

    #if is_affine(M) {
        result.basis.cols[0].x, result.basis.cols[0].y = c * scale.x, s * scale.x;
        result.basis.cols[1].x, result.basis.cols[1].y = -s * scale.y, c * scale.y;
        result.origin.x, result.origin.y = translation.x, translation.y;
    } else {
        result.cols[0].x, result.cols[0].y = c * scale.x, s * scale.x;
        result.cols[1].x, result.cols[1].y = -s * scale.y, c * scale.y;
        result.cols[2].x, result.cols[2].y = translation.x, translation.y;
    }

    return result;
}

// The scale, angle and translation that [from_scale_angle_translation] combines, from a `Mat3` or
// `Affine2` without shear. A mirroring transform gets a negative X scale.
//
// ```jai
// m := from_scale_angle_translation(Mat3, Vec2.{ 2, 3 }, 0.5, Vec2.{ 4, 5 });
// s, a, t := to_scale_angle_translation(m);
// assert(approx_equal(s, Vec2.{ 2, 3 }, 1.0e-6) && approx_equal(a, 0.5, 1.0e-6) && t == Vec2.{ 4, 5 });
// ```
to_scale_angle_translation :: (m: $M) -> scale: Vec(2, M.T), angle: M.T, translation: Vec(2, M.T) #modify {
    return is_2d_transform_target(M, "to_scale_angle_translation");
} {
    T :: M.T;
    V :: Vec(2, T);

    #if is_affine(M) {
        x_axis := V.{ m.basis.cols[0].x, m.basis.cols[0].y };
        y_axis := V.{ m.basis.cols[1].x, m.basis.cols[1].y };
        translation := V.{ m.origin.x, m.origin.y };
    } else {
        x_axis := V.{ m.cols[0].x, m.cols[0].y };
        y_axis := V.{ m.cols[1].x, m.cols[1].y };
        translation := V.{ m.cols[2].x, m.cols[2].y };
    }

    det := perp_dot(x_axis, y_axis);
    scale := V.{ length(x_axis) * ifx det < 0 then -1 else 1, length(y_axis) };
    angle := Math.atan2(x_axis.y / scale.x, x_axis.x / scale.x);

    return scale, angle, translation;
}

// A 2x2 matrix that scales by `scale`, then rotates by `angle` radians counterclockwise.
//
// ```jai
// m := from_scale_angle(Mat2, Vec2.{ 2, 3 }, 1.5707964);
// assert(approx_equal(m * Vec2.X, Vec2.{ 0, 2 }, 1.0e-6) && approx_equal(m * Vec2.Y, Vec2.{ -3, 0 }, 1.0e-6));
// ```
from_scale_angle :: inline ($M: Type, scale: Vec(2, M.T), angle: M.T) -> M #modify {
    ok, message := is_matrix_type(M);
    if !ok return false, tprint("Linear: from_scale_angle gives a Mat2 or DMat2, not %", short_name(M));
    if matrix_size(M) != 2 return false, tprint("Linear: from_scale_angle gives a Mat2 or DMat2, not %; use from_scale_angle_translation for a 2D transform", short_name(M));
    return true, "";
} {
    s, c := Math.sin(angle), Math.cos(angle);
    return from_cols(Vec(2, M.T).{ c * scale.x, s * scale.x }, Vec(2, M.T).{ -s * scale.y, c * scale.y });
}

#scope_module

is_matrix_type :: (M: Type) -> bool, string {
    info := cast(*Type_Info) M;
    if info.type == .STRUCT && (cast(*Type_Info_Struct) info).polymorph_source_struct == type_info(Mat) return true, "";
    return false, tprint("Linear: % is not a matrix type", short_name(M));
}

is_quaternion :: (Q: Type) -> bool {
    info := cast(*Type_Info) Q;
    return info.type == .STRUCT && (cast(*Type_Info_Struct) info).polymorph_source_struct == type_info(Quat_Of);
}

is_affine :: (A: Type) -> bool {
    info := cast(*Type_Info) A;
    return info.type == .STRUCT && (cast(*Type_Info_Struct) info).polymorph_source_struct == type_info(Affine);
}

matrix_size :: (M: Type) -> int {
    for struct_members(M) {
        if it.name == "cols" return (cast(*Type_Info_Array) it.type).array_count;
    }

    return 0;
}

affine_size :: (A: Type) -> int {
    for struct_members(A) {
        if it.name == "origin" return lane_count(cast(Type) it.type);
    }

    return 0;
}

matrix_element :: (M: Type) -> Type {
    for struct_members(M) {
        if it.name == "cols" return element_of(cast(Type) (cast(*Type_Info_Array) it.type).element_type);
        if it.name == "basis" return matrix_element(cast(Type) it.type);
    }

    return element_of(M);
}

matrix_fits_vector :: (M: Type, V: Type) -> bool, string {
    if lane_count(V) != matrix_size(M) || element_of(V) != matrix_element(M) {
        return false, tprint("Linear: a % multiplies a %-element vector of %, not %", short_name(M), matrix_size(M), matrix_element(M), short_name(V));
    }

    return true, "";
}

matrix_takes_point :: (M: Type, V: Type, what: string) -> bool, string {
    size := ifx is_affine(M) then affine_size(M) else matrix_size(M) - 1;
    if lane_count(V) != size || element_of(V) != matrix_element(M) {
        return false, tprint("Linear: % with a % takes a %-element vector of %, not %", what, short_name(M), size, matrix_element(M), short_name(V));
    }

    return true, "";
}

// The vector an untyped literal stands for beside a matrix or affine transform in a point call.
point_vector_type :: (M: Type) -> Type {
    size := ifx is_affine(M) then affine_size(M) else matrix_size(M) - 1;
    return float_vector_type(size, matrix_element(M));
}

matrix_takes_scale :: (M: Type, V: Type) -> bool, string {
    n := matrix_size(M);
    if element_of(V) != matrix_element(M) || (lane_count(V) != n && lane_count(V) != n - 1) {
        return false, tprint("Linear: scale(%) takes a vector of % or % elements of %, not %", short_name(M), n, n - 1, matrix_element(M), short_name(V));
    }

    return true, "";
}

is_3d_rotation_target :: (M: Type, what: string) -> bool, string {
    if is_quaternion(M) return true, "";
    if is_affine(M) && affine_size(M) == 3 return true, "";

    ok, _ := is_matrix_type(M);
    if ok && matrix_size(M) >= 3 return true, "";

    return false, tprint("Linear: % gives a Mat3, Mat4, Quat or Affine3 (or their float64 forms), not %", what, short_name(M));
}

is_2d_rotation_target :: (M: Type) -> bool, string {
    if is_affine(M) && affine_size(M) == 2 return true, "";
    ok, _ := is_matrix_type(M);
    if ok && matrix_size(M) <= 3 return true, "";
    return false, tprint("Linear: rotation gives a 2D transform (Mat2, Mat3 or Affine2), not %; use rotation_x, rotation_y, rotation_z or from_axis_angle", short_name(M));
}

is_placement_target :: (M: Type, what: string) -> bool, string {
    if is_affine(M) && affine_size(M) == 3 return true, "";
    ok, _ := is_matrix_type(M);
    if ok && matrix_size(M) == 4 return true, "";
    return false, tprint("Linear: % works with a Mat4 or Affine3 (or their float64 forms), not %", what, short_name(M));
}

is_2d_transform_target :: (M: Type, what: string) -> bool, string {
    if is_affine(M) && affine_size(M) == 2 return true, "";
    ok, _ := is_matrix_type(M);
    if ok && matrix_size(M) == 3 return true, "";
    return false, tprint("Linear: % works with a Mat3 or Affine2 (or their float64 forms), not %", what, short_name(M));
}

is_uniform_scale_target :: (M: Type) -> bool, string {
    if is_affine(M) return true, "";
    ok, _ := is_matrix_type(M);
    if ok && matrix_size(M) == 4 return true, "";
    return false, tprint("Linear: scale with one number gives a Mat4 or an Affine (or their float64 forms), not %; pass a vector, such as scale(%, Vec2.{ 2, 2 })", short_name(M), short_name(M));
}

// A Mat3, Mat4 or Affine3 whose rotation part has the columns `x`, `y`, `z`.
with_rotation :: inline ($M: Type, x: Vec(3, M.T), y: Vec(3, M.T), z: Vec(3, M.T)) -> M {
    result: M;

    #if is_affine(M) {
        result.basis.cols[0].x, result.basis.cols[0].y, result.basis.cols[0].z = x.x, x.y, x.z;
        result.basis.cols[1].x, result.basis.cols[1].y, result.basis.cols[1].z = y.x, y.y, y.z;
        result.basis.cols[2].x, result.basis.cols[2].y, result.basis.cols[2].z = z.x, z.y, z.z;
    } else {
        result.cols[0].x, result.cols[0].y, result.cols[0].z = x.x, x.y, x.z;
        result.cols[1].x, result.cols[1].y, result.cols[1].z = y.x, y.y, y.z;
        result.cols[2].x, result.cols[2].y, result.cols[2].z = z.x, z.y, z.z;
    }

    return result;
}

// The axes (0 is X) of the three rotations of `order`, first to last.
euler_axes :: (order: Euler_Order) -> int, int, int {
    if #complete order == {
        case .XYZ; return 0, 1, 2;
        case .XZY; return 0, 2, 1;
        case .YXZ; return 1, 0, 2;
        case .YZX; return 1, 2, 0;
        case .ZXY; return 2, 0, 1;
        case .ZYX; return 2, 1, 0;
    }
}

axis_rotation :: inline ($Q: Type, axis: int, angle: Q.T) -> Q {
    if axis == 0 return rotation_x(Q, angle);
    if axis == 1 return rotation_y(Q, angle);
    return rotation_z(Q, angle);
}

// The adjugate (transposed cofactors) and determinant of a 4x4 matrix, from the 2x2
// subdeterminants of its top and bottom halves.
four_by_four_adjugate :: (m: Mat(4, $T), $determinant_only := false) -> Mat(4, T), T {
    a := m.cols[0];
    b := m.cols[1];
    c := m.cols[2];
    d := m.cols[3];

    // 2x2 determinants of rows 0-1 and of rows 2-3, for each pair of columns.
    s0 := a.x * b.y - b.x * a.y;
    s1 := a.x * c.y - c.x * a.y;
    s2 := a.x * d.y - d.x * a.y;
    s3 := b.x * c.y - c.x * b.y;
    s4 := b.x * d.y - d.x * b.y;
    s5 := c.x * d.y - d.x * c.y;

    c5 := c.z * d.w - d.z * c.w;
    c4 := b.z * d.w - d.z * b.w;
    c3 := b.z * c.w - c.z * b.w;
    c2 := a.z * d.w - d.z * a.w;
    c1 := a.z * c.w - c.z * a.w;
    c0 := a.z * b.w - b.z * a.w;

    det := s0 * c5 - s1 * c4 + s2 * c3 + s3 * c2 - s4 * c1 + s5 * c0;
    result: Mat(4, T) = ---;

    #if determinant_only return result, det;

    result.cols[0] = .{ b.y * c5 - c.y * c4 + d.y * c3, -a.y * c5 + c.y * c2 - d.y * c1, a.y * c4 - b.y * c2 + d.y * c0, -a.y * c3 + b.y * c1 - c.y * c0 };
    result.cols[1] = .{ -b.x * c5 + c.x * c4 - d.x * c3, a.x * c5 - c.x * c2 + d.x * c1, -a.x * c4 + b.x * c2 - d.x * c0, a.x * c3 - b.x * c1 + c.x * c0 };
    result.cols[2] = .{ b.w * s5 - c.w * s4 + d.w * s3, -a.w * s5 + c.w * s2 - d.w * s1, a.w * s4 - b.w * s2 + d.w * s0, -a.w * s3 + b.w * s1 - c.w * s0 };
    result.cols[3] = .{ -b.z * s5 + c.z * s4 - d.z * s3, a.z * s5 - c.z * s2 + d.z * s1, -a.z * s4 + b.z * s2 - d.z * s0, a.z * s3 - b.z * s1 + c.z * s0 };

    return result, det;
}
