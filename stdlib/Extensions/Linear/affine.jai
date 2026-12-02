// Affine transform operators and functions. Constructors shared with matrices (translation,
// scale, rotations, from_quat, from_scale_rotation_translation) are in matrix.jai.

// The composition: `a * b` applies `b`, then `a`.
//
// ```jai
// a := translation(Affine2, Vec2.{ 1, 0 }) * rotation(Affine2, 1.5707964);
// assert(approx_equal(transform_point(a, Vec2.X), Vec2.{ 1, 1 }, 1.0e-6));
// ```
operator * :: inline (a: $A/Affine, b: $B/Affine) -> A #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "*", numeric = false);
} {
    result: A = ---;
    result.basis = a.basis * b.basis;
    result.origin = a.basis * b.origin + a.origin;
    return result;
}

// True when the basis and origin are equal.
//
// ```jai
// assert(Affine3.IDENTITY == Affine3.{});
// ```
operator == :: inline (a: $A/Affine, b: $B/Affine) -> bool #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "==", numeric = false);
} {
    return a.basis == b.basis && a.origin == b.origin;
}

// `a` applied to the point `p`: `basis * p + origin`.
//
// ```jai
// a := translation(Affine3, Vec3.{ 1, 2, 3 });
// assert(transform_point(a, Vec3.ONE) == Vec3.{ 2, 3, 4 });
// ```
transform_point :: inline (a: $A/Affine, p: $V/Vec) -> V #modify {
    if V == void V = point_vector_type(A);
    return matrix_takes_point(A, V, "transform_point");
} {
    return a.basis * p + convert(V, a.origin);
}

// `a` applied to the direction `v`: `basis * v`, without the translation.
//
// ```jai
// a := translation(Affine3, Vec3.{ 1, 2, 3 });
// assert(transform_vector(a, Vec3.ONE) == Vec3.ONE);
// ```
transform_vector :: inline (a: $A/Affine, v: $V/Vec) -> V #modify {
    if V == void V = point_vector_type(A);
    return matrix_takes_point(A, V, "transform_vector");
} {
    return a.basis * v;
}

// The inverse transform and whether there is one; a basis with a zero determinant has none, and
// then `ok` is false and the result is all zero.
//
// ```jai
// a := translation(Affine3, Vec3.{ 1, 2, 3 }) * rotation_y(Affine3, 0.5);
// inv, ok := inverse(a);
// assert(ok && approx_equal(transform_point(inv, transform_point(a, Vec3.ONE)), Vec3.ONE, 1.0e-6));
// ```
inverse :: (a: $A/Affine) -> A, ok: bool {
    basis, ok := inverse(a.basis);
    result: A = ---;

    if !ok {
        result.basis = type_of(result.basis).ZERO;
        result.origin = type_of(result.origin).ZERO;
        return result, false;
    }

    result.basis = basis;
    result.origin = -(basis * a.origin);

    return result, true;
}

// Whether every element of `a` is within `epsilon` of `b`'s.
//
// ```jai
// assert(approx_equal(rotation_x(Affine3, 0.0000001), Affine3.IDENTITY, 1.0e-6));
// ```
approx_equal :: inline (a: $A/Affine, b: A, epsilon: A.T) -> bool {
    return approx_equal(a.basis, b.basis, epsilon) && approx_equal(a.origin, b.origin, epsilon);
}

// Whether every element is finite.
//
// ```jai
// assert(is_finite(Affine2.IDENTITY));
// ```
is_finite :: inline (a: $A/Affine) -> bool {
    return is_finite(a.basis) && is_finite(a.origin);
}

// `a` as the matrix `To` (`Mat4` from an `Affine3`, `Mat3` from an `Affine2`, or their float64
// forms), with the bottom row `0 ... 0 1`: ready for a shader.
//
// ```jai
// a := translation(Affine3, Vec3.{ 1, 2, 3 });
// assert(convert(Mat4, a) == translation(Mat4, Vec3.{ 1, 2, 3 }));
// ```
convert :: ($To: Type, a: $From/Affine) -> To #modify {
    ok, message := is_matrix_type(To);
    if !ok return false, message;
    if matrix_size(To) != affine_size(From) + 1 return false, tprint("Linear: a % converts to a %x% matrix, not %", short_name(From), affine_size(From) + 1, affine_size(From) + 1, short_name(To));
    return true, "";
} {
    result: To;

    for c: 0..From.D - 1 {
        for r: 0..From.D - 1 result.cols[c].e[r] = cast(To.T) a.basis.cols[c].e[r];
    }

    for r: 0..From.D - 1 result.cols[From.D].e[r] = cast(To.T) a.origin.e[r];

    return result;
}

// `a` as the affine transform `To`: the elements cast to its float type, and between `Affine3` and
// `Affine3A`. Both must have the same dimension.
//
// ```jai
// a := translation(Affine3, Vec3.{ 1, 2, 3 });
// assert(convert(Affine3A, a) == translation(Affine3A, Vec3.{ 1, 2, 3 }));
// assert(convert(DAffine3, a) == translation(DAffine3, DVec3.{ 1, 2, 3 }));
// ```
convert :: ($To: Type, a: $From/Affine) -> To #modify {
    if !is_affine(To) return false, "";
    if affine_size(To) != affine_size(From) return false, tprint("Linear: a % converts to a %-dimensional affine transform, not %", short_name(From), affine_size(From), short_name(To));
    return true, "";
} {
    return .{ convert(type_of(To.basis), a.basis), convert(type_of(To.origin), a.origin) };
}

// The matrix `m` (`Mat4` or `Mat3`) as the affine transform `To`. The bottom row is dropped, so
// a projection loses its perspective.
//
// ```jai
// m := translation(Mat4, Vec3.{ 1, 2, 3 }) * rotation_x(Mat4, 0.5);
// a := convert(Affine3, m);
// assert(convert(Mat4, a) == m);
// ```
convert :: ($To: Type, m: $From/Mat) -> To #modify {
    if !is_affine(To) return false, "";
    if matrix_size(From) != affine_size(To) + 1 return false, tprint("Linear: a % comes from a %x% matrix, not %", short_name(To), affine_size(To) + 1, affine_size(To) + 1, short_name(From));
    return true, "";
} {
    result: To = ---;

    for c: 0..To.D - 1 {
        for r: 0..To.D - 1 result.basis.cols[c].e[r] = cast(To.T) m.cols[c].e[r];
    }

    for r: 0..To.D - 1 result.origin.e[r] = cast(To.T) m.cols[To.D].e[r];

    return result;
}
