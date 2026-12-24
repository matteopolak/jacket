// Vector operators, constructors, conversions and componentwise functions.

// ---- Operators ----

// Componentwise sum. Both sides must be the same vector type; `Vec3 + IVec3` is a compile error that
// names the fix, `convert`.
//
// ```jai
// assert(Vec2.{ 1, 2 } + Vec2.{ 10, 20 } == Vec2.{ 11, 22 });
// ```
operator + :: inline (a: $A/Vec, b: $B/Vec) -> A #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "+");
} {
    result: A = ---;
    #insert #run per_lane(A.N, "result.# = a.# + b.#;");
    return result;
}

// Componentwise difference.
//
// ```jai
// assert(IVec2.{ 5, 5 } - IVec2.{ 1, 2 } == IVec2.{ 4, 3 });
// ```
operator - :: inline (a: $A/Vec, b: $B/Vec) -> A #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "-");
} {
    result: A = ---;
    #insert #run per_lane(A.N, "result.# = a.# - b.#;");
    return result;
}

// Componentwise product (not a dot or cross product; see [dot] and [cross]).
//
// ```jai
// assert(Vec3.{ 1, 2, 3 } * Vec3.{ 2, 2, 2 } == Vec3.{ 2, 4, 6 });
// ```
operator * :: inline (a: $A/Vec, b: $B/Vec) -> A #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "*");
} {
    result: A = ---;
    #insert #run per_lane(A.N, "result.# = a.# * b.#;");
    return result;
}

// Componentwise quotient. Integer elements divide as integers do.
//
// ```jai
// assert(Vec2.{ 1, 9 } / Vec2.{ 2, 3 } == Vec2.{ 0.5, 3 });
// ```
operator / :: inline (a: $A/Vec, b: $B/Vec) -> A #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "/");
} {
    result: A = ---;
    #insert #run per_lane(A.N, "result.# = a.# / b.#;");
    return result;
}

// Every element plus the scalar `s`, written on either side.
//
// ```jai
// assert(Vec2.{ 1, 2 } + 1 == Vec2.{ 2, 3 } && 1 + Vec2.{ 1, 2 } == Vec2.{ 2, 3 });
// ```
operator + :: inline (a: $V/Vec, s: V.T) -> V #symmetric #modify {
    return numeric_elements(V, "+");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = a.# + s;");
    return result;
}

// Every element times the scalar `s`, written on either side.
//
// ```jai
// assert(2 * Vec3.{ 1, 2, 3 } == Vec3.{ 2, 4, 6 } && Vec3.{ 1, 2, 3 } * 2 == Vec3.{ 2, 4, 6 });
// ```
operator * :: inline (a: $V/Vec, s: V.T) -> V #symmetric #modify {
    return numeric_elements(V, "*");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = a.# * s;");
    return result;
}

// Every element minus the scalar `s`.
//
// ```jai
// assert(Vec2.{ 3, 4 } - 1 == Vec2.{ 2, 3 });
// ```
operator - :: inline (a: $V/Vec, s: V.T) -> V #modify {
    return numeric_elements(V, "-");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = a.# - s;");
    return result;
}

// The scalar `s` minus every element.
//
// ```jai
// assert(1 - Vec2.{ 0.25, 1 } == Vec2.{ 0.75, 0 });
// ```
operator - :: inline (s: V.T, a: $V/Vec) -> V #modify {
    return numeric_elements(V, "-");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = s - a.#;");
    return result;
}

// Every element divided by the scalar `s`.
//
// ```jai
// assert(Vec2.{ 2, 4 } / 2 == Vec2.{ 1, 2 });
// ```
operator / :: inline (a: $V/Vec, s: V.T) -> V #modify {
    return numeric_elements(V, "/");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = a.# / s;");
    return result;
}

// The scalar `s` divided by every element.
//
// ```jai
// assert(1 / Vec2.{ 2, 4 } == Vec2.{ 0.5, 0.25 });
// ```
operator / :: inline (s: V.T, a: $V/Vec) -> V #modify {
    return numeric_elements(V, "/");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = s / a.#;");
    return result;
}

// Componentwise remainder, for integer elements: each takes the sign of its dividend, as `%` does
// on integers.
//
// ```jai
// assert(IVec2.{ 7, -7 } % IVec2.{ 4, 4 } == IVec2.{ 3, -3 });
// ```
operator % :: inline (a: $A/Vec, b: $B/Vec) -> A #modify {
    if B == void B = A;
    else if A == void A = B;

    ok, message := same_operands(A, B, "%", numeric = false);
    if !ok return false, message;

    return integer_elements(A, "%");
} {
    result: A = ---;
    #insert #run per_lane(A.N, "result.# = a.# % b.#;");
    return result;
}

// Every element's remainder after dividing by the scalar `s`, for integer elements.
//
// ```jai
// assert(UVec3.{ 5, 6, 7 } % 3 == UVec3.{ 2, 0, 1 });
// ```
operator % :: inline (a: $V/Vec, s: V.T) -> V #modify {
    return integer_elements(V, "%");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = a.# % s;");
    return result;
}

// Every element negated. Unsigned vectors have no negation.
//
// ```jai
// assert(-Vec2.{ 1, -2 } == Vec2.{ -1, 2 });
// ```
operator - :: inline (a: $V/Vec) -> V #modify {
    return signed_elements(V, "-");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = -a.#;");
    return result;
}

// True when every element is equal, as `==` compares the element type (so a NaN element is never
// equal). For a tolerance use [approx_equal]; for a mask per element use [equal].
//
// ```jai
// assert(Vec2.{ 1, 2 } == Vec2.{ 1, 2 } && Vec2.{ 1, 2 } != Vec2.{ 1, 3 });
// ```
operator == :: inline (a: $A/Vec, b: $B/Vec) -> bool #modify {
    if B == void B = A;
    else if A == void A = B;
    return same_operands(A, B, "==", numeric = false);
} {
    return #insert #run lanes_joined(A.N, "a.# == b.#", " && ");
}

// Element `i` (0 is `x`), checked against N like an array index. It is a place, so `v[i] = 5`
// and `v[i] += 1` work.
//
// ```jai
// v: IVec2;
// v[1] = 5;
// v[1] += 1;
// assert(v.y == 6 && v[1] == 6 && IVec3.{ 7, 8, 9 }[2] == 9);
// ```
operator *[] :: inline (v: *$V/Vec, i: int) -> *V.T {
    return *v.e[i];
}

// ---- Making and converting vectors ----

// A vector with every element set to `value`.
//
// ```jai
// assert(splat(Vec3, 2) == Vec3.{ 2, 2, 2 });
// assert(splat(BVec2, true) == BVec2.TRUE);
// ```
splat :: inline ($V: Type, value: V.T) -> V #modify {
    return is_vector_type(V);
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = value;");
    return result;
}

// `v` as the vector type `To` of the same length: each element cast to `To`'s element type
// (floats to integers truncate toward zero), `true` and `false` to 1 and 0, and numbers to
// `true` when not zero. This is how to mix element types or move between Vec3 and Vec3A.
//
// ```jai
// assert(convert(IVec2, Vec2.{ 1.9, -1.9 }) == IVec2.{ 1, -1 });
// assert(convert(Vec3A, Vec3.{ 1, 2, 3 }).z == 3);
// assert(convert(Vec2, BVec2.{ true, false }) == Vec2.{ 1, 0 });
// ```
convert :: inline ($To: Type, v: $From/Vec) -> To #modify {
    ok, message := is_vector_type(To);
    if !ok return false, message;

    if lane_count(To) != lane_count(From) {
        return false, tprint("Linear: convert keeps the length; % has % elements and % has %; use extend or truncate", short_name(From), lane_count(From), short_name(To), lane_count(To));
    }

    return true, "";
} {
    result: To = ---;
    #insert #run convert_lanes(To.N, To.T, From.T);
    return result;
}

// `v` with one more element, `last`, at the end.
//
// ```jai
// assert(extend(Vec3.{ 1, 2, 3 }, 1) == Vec4.{ 1, 2, 3, 1 });
// ```
extend :: inline (v: $V/Vec, last: V.T) -> Vec(V.N + 1, V.T) #modify {
    if lane_count(V) == 4 return false, tprint("Linear: extend needs a 2- or 3-element vector, not %", short_name(V));
    return true, "";
} {
    result: Vec(V.N + 1, V.T) = ---;
    #insert #run per_lane(V.N, "result.# = v.#;");
    result.e[V.N] = last;
    return result;
}

// `v` without its last element.
//
// ```jai
// assert(truncate(Vec4.{ 1, 2, 3, 4 }) == Vec3.{ 1, 2, 3 });
// ```
truncate :: inline (v: $V/Vec) -> Vec(V.N - 1, V.T) #modify {
    if lane_count(V) == 2 return false, tprint("Linear: truncate needs a 3- or 4-element vector, not %", short_name(V));
    return true, "";
} {
    result: Vec(V.N - 1, V.T) = ---;
    #insert #run per_lane(V.N - 1, "result.# = v.#;");
    return result;
}

// The elements named by `pattern`, checked at compile time: 2 to 4 of `x`, `y`, `z`, `w` (or `r`,
// `g`, `b`, `a`), each one the vector has. The result has the pattern's length and `v`'s element
// type.
//
// ```jai
// v := Vec4.{ 1, 2, 3, 4 };
// assert(swizzle(v, "zyx") == Vec3.{ 3, 2, 1 });
// assert(swizzle(v, "xxyy") == Vec4.{ 1, 1, 2, 2 });
// assert(swizzle(Vec3.{ 1, 0, 0 }, "rg") == Vec2.{ 1, 0 });
// ```
swizzle :: inline (v: $V/Vec, $pattern: string) -> Vec(pattern.count, V.T) #modify {
    return swizzle_pattern_valid(V, pattern);
} {
    result: Vec(pattern.count, V.T) = ---;
    #insert #run swizzle_lanes(pattern);
    return result;
}

// ---- Products, lengths and directions ----

// The dot product: the sum of the componentwise products.
//
// ```jai
// assert(dot(Vec3.{ 1, 2, 3 }, Vec3.{ 4, 5, 6 }) == 32);
// ```
dot :: inline (a: $V/Vec, b: V) -> V.T #modify {
    return numeric_elements(V, "dot");
} {
    return #insert #run lanes_joined(V.N, "a.# * b.#", " + ");
}

// The cross product of two 3-element vectors: perpendicular to both, right-handed, with length
// `|a| |b| sin(angle)`.
//
// ```jai
// assert(cross(Vec3.X, Vec3.Y) == Vec3.Z);
// ```
cross :: inline (a: $V/Vec, b: V) -> V #modify {
    if lane_count(V) != 3 return false, tprint("Linear: cross needs 3-element vectors, not %; for 2D use perp_dot", short_name(V));
    return signed_elements(V, "cross");
} {
    result: V = ---;
    result.x = a.y * b.z - a.z * b.y;
    result.y = a.z * b.x - a.x * b.z;
    result.z = a.x * b.y - a.y * b.x;

    return result;
}

// `v` turned 90 degrees counterclockwise: `(-y, x)`.
//
// ```jai
// assert(perp(Vec2.{ 1, 0 }) == Vec2.{ 0, 1 });
// ```
perp :: inline (v: $V/Vec) -> V #modify {
    if lane_count(V) != 2 return false, tprint("Linear: perp needs a 2-element vector, not %", short_name(V));
    return signed_elements(V, "perp");
} {
    return .{ -v.y, v.x };
}

// The 2D cross product `a.x * b.y - a.y * b.x`: positive when `b` is counterclockwise from `a`,
// and the signed area of the parallelogram they span.
//
// ```jai
// assert(perp_dot(Vec2.{ 1, 0 }, Vec2.{ 0, 1 }) == 1);
// ```
perp_dot :: inline (a: $V/Vec, b: V) -> V.T #modify {
    if lane_count(V) != 2 return false, tprint("Linear: perp_dot needs 2-element vectors, not %", short_name(V));
    return signed_elements(V, "perp_dot");
} {
    return a.x * b.y - a.y * b.x;
}

// The squared length, `dot(v, v)`: cheaper than [length] and enough to compare lengths.
//
// ```jai
// assert(length_squared(Vec2.{ 3, 4 }) == 25);
// ```
length_squared :: inline (v: $V/Vec) -> V.T #modify {
    return numeric_elements(V, "length_squared");
} {
    return dot(v, v);
}

// The Euclidean length.
//
// ```jai
// assert(length(Vec2.{ 3, 4 }) == 5);
// ```
length :: inline (v: $V/Vec) -> V.T #modify {
    return float_elements(V, "length");
} {
    return Math.sqrt(dot(v, v));
}

// The distance between two points.
//
// ```jai
// assert(distance(Vec2.{ 1, 1 }, Vec2.{ 4, 5 }) == 5);
// ```
distance :: inline (a: $V/Vec, b: V) -> V.T #modify {
    return float_elements(V, "distance");
} {
    return length(b - a);
}

// The squared distance between two points.
//
// ```jai
// assert(distance_squared(IVec2.{ 1, 1 }, IVec2.{ 4, 5 }) == 25);
// ```
distance_squared :: inline (a: $V/Vec, b: V) -> V.T #modify {
    return numeric_elements(V, "distance_squared");
} {
    return length_squared(b - a);
}

// `v` scaled to length 1. A zero, infinite or NaN vector gives NaN elements; use
// [normalize_or_zero] or [normalize_or] when `v` can be zero.
//
// ```jai
// assert(normalize(Vec2.{ 0, 5 }) == Vec2.{ 0, 1 });
// ```
normalize :: inline (v: $V/Vec) -> V #modify {
    return float_elements(V, "normalize");
} {
    return v * (1 / length(v));
}

// `v` scaled to length 1, or `fallback` when `v` is zero or not finite.
//
// ```jai
// assert(normalize_or(Vec3.ZERO, Vec3.Y) == Vec3.Y);
// ```
normalize_or :: inline (v: $V/Vec, fallback: V) -> V #modify {
    return float_elements(V, "normalize_or");
} {
    reciprocal := 1 / length(v);
    if reciprocal > 0 && scalar_is_finite(reciprocal) return v * reciprocal;
    return fallback;
}

// `v` scaled to length 1, or the zero vector when `v` is zero or not finite.
//
// ```jai
// assert(normalize_or_zero(Vec2.{ 0, 0 }) == Vec2.ZERO);
// assert(normalize_or_zero(Vec2.{ 2, 0 }) == Vec2.X);
// ```
normalize_or_zero :: inline (v: $V/Vec) -> V #modify {
    return float_elements(V, "normalize_or_zero");
} {
    return normalize_or(v, V.ZERO);
}

// Whether `v` has length 1, within `2.0e-4` on the squared length (float32 rounding).
//
// ```jai
// assert(is_normalized(Vec3.X) && !is_normalized(Vec3.{ 1, 1, 0 }));
// ```
is_normalized :: inline (v: $V/Vec) -> bool #modify {
    return float_elements(V, "is_normalized");
} {
    return scalar_abs(length_squared(v) - 1) <= 2.0e-4;
}

// `v` with its length limited to [`low`, `high`]; the zero vector stays zero.
//
// ```jai
// assert(clamp_length(Vec2.{ 10, 0 }, 0, 2) == Vec2.{ 2, 0 });
// ```
clamp_length :: inline (v: $V/Vec, low: V.T, high: V.T) -> V #modify {
    return float_elements(V, "clamp_length");
} {
    squared := length_squared(v);
    if squared > high * high return v * (high / Math.sqrt(squared));
    if squared < low * low && squared > 0 return v * (low / Math.sqrt(squared));
    return v;
}

// The angle between two vectors in radians, from 0 to pi. Neither needs to be normalized.
//
// ```jai
// assert(approx_equal(angle_between(Vec2.X, Vec2.Y), 1.5707964, 1.0e-6));
// ```
angle_between :: inline (a: $V/Vec, b: V) -> V.T #modify {
    return float_elements(V, "angle_between");
} {
    u := largest_element_to_one(a);
    w := largest_element_to_one(b);
    cosine := dot(u, w) / Math.sqrt(length_squared(u) * length_squared(w));
    return Math.acos(scalar_clamp(cosine, -1, 1));
}

// The angle from `a` to `b` in radians, from -pi to pi, positive counterclockwise.
//
// ```jai
// assert(approx_equal(signed_angle(Vec2.Y, Vec2.X), -1.5707964, 1.0e-6));
// ```
signed_angle :: inline (a: $V/Vec, b: V) -> V.T #modify {
    if lane_count(V) != 2 return false, tprint("Linear: signed_angle needs 2-element vectors, not %", short_name(V));
    return float_elements(V, "signed_angle");
} {
    u := largest_element_to_one(a);
    w := largest_element_to_one(b);
    return Math.atan2(perp_dot(u, w), dot(u, w));
}

// The unit vector at `angle` radians counterclockwise from +X: `(cos, sin)`.
//
// ```jai
// assert(approx_equal(from_angle(Vec2, 1.5707964), Vec2.Y, 1.0e-6));
// ```
from_angle :: inline ($V: Type, angle: V.T) -> V #modify {
    return has_lanes(V, 2, "from_angle");
} {
    return .{ Math.cos(angle), Math.sin(angle) };
}

// `v` turned `angle` radians counterclockwise.
//
// ```jai
// assert(approx_equal(rotate(Vec2.{ 2, 0 }, 1.5707964), Vec2.{ 0, 2 }, 1.0e-6));
// ```
rotate :: inline (v: $V/Vec, angle: V.T) -> V #modify {
    return has_lanes(V, 2, "rotate");
} {
    c, s := Math.cos(angle), Math.sin(angle);
    return .{ v.x * c - v.y * s, v.x * s + v.y * c };
}

// The part of `a` along `onto`: `onto * dot(a, onto) / dot(onto, onto)`. `onto` need not be
// normalized but must not be zero.
//
// ```jai
// assert(project(Vec2.{ 3, 4 }, Vec2.{ 2, 0 }) == Vec2.{ 3, 0 });
// ```
project :: inline (a: $V/Vec, onto: V) -> V #modify {
    return float_elements(V, "project");
} {
    return onto * (dot(a, onto) / dot(onto, onto));
}

// The part of `a` perpendicular to `from`: `a - project(a, from)`.
//
// ```jai
// assert(reject(Vec2.{ 3, 4 }, Vec2.{ 2, 0 }) == Vec2.{ 0, 4 });
// ```
reject :: inline (a: $V/Vec, from: V) -> V #modify {
    return float_elements(V, "reject");
} {
    return a - project(a, from);
}

// `v` mirrored about the plane with unit normal `normal`: how a ball bounces off a wall.
//
// ```jai
// assert(reflect(Vec2.{ 1, -1 }, Vec2.Y) == Vec2.{ 1, 1 });
// ```
reflect :: inline (v: $V/Vec, normal: V) -> V #modify {
    return float_elements(V, "reflect");
} {
    return v - normal * (2 * dot(v, normal));
}

// The direction of a ray `v` (unit length) bent through a surface with unit normal `normal`, where
// `eta` is the ratio of refractive indices (outside over inside). Total internal reflection
// gives the zero vector.
//
// ```jai
// assert(refract(Vec2.{ 0, -1 }, Vec2.Y, 1) == Vec2.{ 0, -1 });
// ```
refract :: inline (v: $V/Vec, normal: V, eta: V.T) -> V #modify {
    return float_elements(V, "refract");
} {
    d := dot(normal, v);
    k := 1 - eta * eta * (1 - d * d);
    if k < 0 return V.ZERO;
    return v * eta - normal * (eta * d + Math.sqrt(k));
}

// A unit vector perpendicular to the 3-element vector `v`, which must be nonzero. Handy to build a
// basis around a normal.
//
// ```jai
// p := any_perpendicular(Vec3.{ 0, 0, 2 });
// assert(dot(p, Vec3.Z) == 0 && is_normalized(p));
// ```
any_perpendicular :: inline (v: $V/Vec) -> V #modify {
    return has_lanes(V, 3, "any_perpendicular");
} {
    other := ifx scalar_abs(v.x) > scalar_abs(v.z) then V.{ -v.y, v.x, 0 } else V.{ 0, -v.z, v.y };
    return normalize(other);
}

// The part of `a` along the unit vector `onto`: `onto * dot(a, onto)`. [project] without the
// division, for a direction that is already normalized.
//
// ```jai
// assert(project_normalized(Vec2.{ 3, 4 }, Vec2.X) == Vec2.{ 3, 0 });
// ```
project_normalized :: inline (a: $V/Vec, onto: V) -> V #modify {
    return float_elements(V, "project_normalized");
} {
    return onto * dot(a, onto);
}

// The part of `a` perpendicular to the unit vector `from`: `a - from * dot(a, from)`.
//
// ```jai
// assert(reject_normalized(Vec2.{ 3, 4 }, Vec2.X) == Vec2.{ 0, 4 });
// ```
reject_normalized :: inline (a: $V/Vec, from: V) -> V #modify {
    return float_elements(V, "reject_normalized");
} {
    return a - from * dot(a, from);
}

// Two unit vectors that are perpendicular to each other and to the unit 3-element vector `v`: with
// `v` they make a basis, such as for a tangent frame around a normal.
//
// ```jai
// a, b := any_orthonormal_pair(Vec3.Y);
// assert(is_normalized(a) && is_normalized(b) && approx_equal(dot(a, b), 0, 1.0e-6));
// assert(approx_equal(dot(a, Vec3.Y), 0, 1.0e-6) && approx_equal(dot(b, Vec3.Y), 0, 1.0e-6));
// ```
any_orthonormal_pair :: inline (v: $V/Vec) -> V, V #modify {
    return has_lanes(V, 3, "any_orthonormal_pair");
} {
    side: V.T = ifx v.z < 0 then -1 else 1;
    k := -1 / (side + v.z);
    b := v.x * v.y * k;

    return .{ 1 + side * v.x * v.x * k, side * b, -side * v.x }, .{ b, side + v.y * v.y * k, -v.y };
}

// The angle of a 2D vector from +X in radians, from -pi to pi, positive counterclockwise: the
// inverse of [from_angle], times the length.
//
// ```jai
// assert(approx_equal(to_angle(Vec2.Y), 1.5707964, 1.0e-6) && to_angle(Vec2.X) == 0);
// ```
to_angle :: inline (v: $V/Vec) -> V.T #modify {
    if lane_count(V) != 2 return false, tprint("Linear: to_angle needs a 2-element vector, not %", short_name(V));
    return float_elements(V, "to_angle");
} {
    return Math.atan2(v.y, v.x);
}

// Spherical interpolation from the 3-element vector `a` to `b` at `t`: the direction turns at a
// constant rate along the arc, and the length moves linearly from one length to the other. Neither
// may be zero. Opposite vectors turn about any axis perpendicular to `a`.
//
// ```jai
// v := slerp(Vec3.X, Vec3.Y, 0.5);
// assert(approx_equal(v, Vec3.{ 0.70710677, 0.70710677, 0 }, 1.0e-6));
// assert(approx_equal(slerp(Vec3.X, Vec3.{ 0, 3, 0 }, 1), Vec3.{ 0, 3, 0 }, 1.0e-6));
// ```
slerp :: (a: $V/Vec, b: V, t: V.T) -> V #modify {
    return has_lanes(V, 3, "slerp");
} {
    length_a, length_b := length(a), length(b);
    from, to := a / length_a, b / length_b;
    d := scalar_clamp(dot(from, to), -1, 1);
    direction: V = ---;

    if d > 0.9995 {
        direction = normalize(from + (to - from) * t);
    } else if d < -0.9995 {
        side := any_perpendicular(from);
        turn := cast(V.T) Math.PI64 * t;
        direction = from * Math.cos(turn) + side * Math.sin(turn);
    } else {
        theta := Math.acos(d);
        direction = (from * Math.sin((1 - t) * theta) + to * Math.sin(t * theta)) / Math.sin(theta);
    }

    return direction * (length_a + (length_b - length_a) * t);
}

// `a` turned toward `b` by at most `max_angle` radians about their common perpendicular, keeping
// its length; it stops at `b`'s direction. A negative `max_angle` turns away.
//
// ```jai
// v := rotate_towards(Vec3.X, Vec3.Y, 0.25);
// assert(approx_equal(v, Vec3.{ cos(0.25), sin(0.25), 0 }, 1.0e-6));
// assert(approx_equal(rotate_towards(Vec3.X, Vec3.Y, 5), Vec3.Y, 1.0e-6));
// ```
rotate_towards :: (a: $V/Vec, b: V, max_angle: V.T) -> V #modify {
    return has_lanes(V, 3, "rotate_towards");
} {
    T :: V.T;
    u := largest_element_to_one(a);
    w := largest_element_to_one(b);
    axis := convert(Vec(3, T), cross(u, w));

    #if T == float32 epsilon := EPSILON;
    else epsilon := DEPSILON;

    // The arc tangent keeps small angles, which the arc cosine of [angle_between] rounds away.
    between := Math.atan2(length(axis), u.x * w.x + u.y * w.y + u.z * w.z);
    angle := scalar_clamp(max_angle, between - cast(T) (2 * Math.PI64), between);

    // Parallel up to rounding: the sine of the angle between them is a few epsilons or less.
    if length_squared(axis) <= 64 * epsilon * epsilon * length_squared(u) * length_squared(w) {
        axis = convert(Vec(3, T), any_perpendicular(u));
    } else {
        axis = normalize(axis);
    }

    return from_axis_angle(Quat_Of(T), axis, angle) * a;
}

// ---- Interpolation ----

// The point `t` of the way from `a` to `b`: `a + (b - a) * t`. `t` outside [0, 1] extrapolates. Named
// as in GLSL so it never competes with Math's generic `lerp`, which takes a `float` `t`.
//
// ```jai
// assert(mix(Vec2.{ 0, 10 }, Vec2.{ 10, 20 }, 0.5) == Vec2.{ 5, 15 });
// ```
mix :: inline (a: $V/Vec, b: V, t: V.T) -> V #modify {
    return float_elements(V, "mix");
} {
    return a + (b - a) * t;
}

// The point halfway between `a` and `b`: `(a + b) * 0.5`.
//
// ```jai
// assert(midpoint(Vec2.{ 0, 4 }, Vec2.{ 2, 8 }) == Vec2.{ 1, 6 });
// ```
midpoint :: inline (a: $V/Vec, b: V) -> V #modify {
    return float_elements(V, "midpoint");
} {
    return (a + b) * 0.5;
}

// `current` moved toward `target` by at most `max_distance`, stopping at `target` rather than
// passing it. A negative `max_distance` moves away. Within `1.0e-4` of `target` it returns `target`.
//
// ```jai
// assert(move_towards(Vec2.ZERO, Vec2.{ 10, 0 }, 3) == Vec2.{ 3, 0 });
// assert(move_towards(Vec2.{ 9, 0 }, Vec2.{ 10, 0 }, 3) == Vec2.{ 10, 0 });
// ```
move_towards :: inline (current: $V/Vec, target: V, max_distance: V.T) -> V #modify {
    return float_elements(V, "move_towards");
} {
    offset := target - current;
    distance := length(offset);
    if distance <= max_distance || distance <= 1.0e-4 return target;
    return current + offset / distance * max_distance;
}

// The reciprocal `1 / v` of each element. A zero element gives infinity.
//
// ```jai
// assert(recip(Vec3.{ 2, 4, 0.5 }) == Vec3.{ 0.5, 0.25, 2 });
// ```
recip :: inline (v: $V/Vec) -> V #modify {
    return float_elements(V, "recip");
} {
    return 1 / v;
}

// ---- Componentwise functions ----

// The smaller element of each pair.
//
// ```jai
// assert(min(Vec2.{ 1, 5 }, Vec2.{ 3, 2 }) == Vec2.{ 1, 2 });
// ```
min :: inline (a: $V/Vec, b: V) -> V #modify {
    return numeric_elements(V, "min");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = scalar_min(a.#, b.#);");
    return result;
}

// The larger element of each pair.
//
// ```jai
// assert(max(Vec2.{ 1, 5 }, Vec2.{ 3, 2 }) == Vec2.{ 3, 5 });
// ```
max :: inline (a: $V/Vec, b: V) -> V #modify {
    return numeric_elements(V, "max");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = scalar_max(a.#, b.#);");
    return result;
}

// Each element limited to [`low`, `high`] elementwise.
//
// ```jai
// assert(clamp(Vec2.{ -1, 5 }, Vec2.{ 0, 0 }, Vec2.{ 1, 2 }) == Vec2.{ 0, 2 });
// ```
clamp :: inline (v: $V/Vec, low: V, high: V) -> V #modify {
    return numeric_elements(V, "clamp");
} {
    return max(low, min(v, high));
}

// Each element limited to [`low`, `high`], such as a color to [0, 1].
//
// ```jai
// assert(clamp(Vec3.{ -1, 0.5, 2 }, 0, 1) == Vec3.{ 0, 0.5, 1 });
// ```
clamp :: inline (v: $V/Vec, low: V.T, high: V.T) -> V #modify {
    return numeric_elements(V, "clamp");
} {
    return clamp(v, splat(V, low), splat(V, high));
}

// The absolute value of each element (`-0.0` becomes `0`).
//
// ```jai
// assert(abs(IVec2.{ -3, 4 }) == IVec2.{ 3, 4 });
// ```
abs :: inline (v: $V/Vec) -> V #modify {
    return numeric_elements(V, "abs");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = scalar_abs(v.#);");
    return result;
}

// -1, 0 or 1 by the sign of each element; zero and NaN elements stay as they are.
//
// ```jai
// assert(sign(Vec3.{ -2, 0, 5 }) == Vec3.{ -1, 0, 1 });
// ```
sign :: inline (v: $V/Vec) -> V #modify {
    return signed_elements(V, "sign");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = scalar_sign(v.#);");
    return result;
}

// Each element rounded down.
//
// ```jai
// assert(floor(Vec2.{ 1.5, -1.5 }) == Vec2.{ 1, -2 });
// ```
floor :: inline (v: $V/Vec) -> V #modify {
    return float_elements(V, "floor");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = Math.floor(v.#);");
    return result;
}

// Each element rounded up.
//
// ```jai
// assert(ceil(Vec2.{ 1.5, -1.5 }) == Vec2.{ 2, -1 });
// ```
ceil :: inline (v: $V/Vec) -> V #modify {
    return float_elements(V, "ceil");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = Math.ceil(v.#);");
    return result;
}

// Each element rounded to the nearest whole number, halves away from zero.
//
// ```jai
// assert(round(Vec3.{ 1.5, -1.5, 0.4 }) == Vec3.{ 2, -2, 0 });
// ```
round :: inline (v: $V/Vec) -> V #modify {
    return float_elements(V, "round");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = scalar_round(v.#);");
    return result;
}

// Each element rounded toward zero.
//
// ```jai
// assert(trunc(Vec2.{ 1.5, -1.5 }) == Vec2.{ 1, -1 });
// ```
trunc :: inline (v: $V/Vec) -> V #modify {
    return float_elements(V, "trunc");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = scalar_trunc(v.#);");
    return result;
}

// Each element minus its floor, in [0, 1): `fract(-0.25)` is 0.75.
//
// ```jai
// assert(fract(Vec2.{ 1.25, -0.25 }) == Vec2.{ 0.25, 0.75 });
// ```
fract :: inline (v: $V/Vec) -> V #modify {
    return float_elements(V, "fract");
} {
    return v - floor(v);
}

// The square root of each element. A negative element gives NaN.
//
// ```jai
// assert(sqrt(Vec3.{ 4, 9, 16 }) == Vec3.{ 2, 3, 4 });
// ```
sqrt :: inline (v: $V/Vec) -> V #modify {
    return float_elements(V, "sqrt");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = Math.sqrt(v.#);");
    return result;
}

// `e` raised to each element.
//
// ```jai
// assert(exp(Vec2.ZERO) == Vec2.ONE);
// ```
exp :: inline (v: $V/Vec) -> V #modify {
    return float_elements(V, "exp");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = Math.exp(v.#);");
    return result;
}

// The natural logarithm of each element.
//
// ```jai
// assert(log(Vec2.ONE) == Vec2.ZERO);
// ```
log :: inline (v: $V/Vec) -> V #modify {
    return float_elements(V, "log");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = Math.log(v.#);");
    return result;
}

// Each element of `v` raised to `power`: `pow(color, 2.2)` for a gamma curve.
//
// ```jai
// assert(pow(Vec3.{ 2, 3, 4 }, 2) == Vec3.{ 4, 9, 16 });
// ```
pow :: inline (v: $V/Vec, power: V.T) -> V #modify {
    return float_elements(V, "pow");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = Math.pow(v.#, power);");
    return result;
}

// Each element of `v` raised to the matching element of `power`.
//
// ```jai
// assert(pow(Vec2.{ 2, 3 }, Vec2.{ 3, 2 }) == Vec2.{ 8, 9 });
// ```
pow :: inline (v: $V/Vec, power: V) -> V #modify {
    return float_elements(V, "pow");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = Math.pow(v.#, power.#);");
    return result;
}

// The sine of each element, in radians.
//
// ```jai
// assert(sin(Vec2.ZERO) == Vec2.ZERO);
// ```
sin :: inline (v: $V/Vec) -> V #modify {
    return float_elements(V, "sin");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = Math.sin(v.#);");
    return result;
}

// The cosine of each element, in radians.
//
// ```jai
// assert(cos(Vec2.ZERO) == Vec2.ONE);
// ```
cos :: inline (v: $V/Vec) -> V #modify {
    return float_elements(V, "cos");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = Math.cos(v.#);");
    return result;
}

// The remainder of `a` divided by `b`, from 0 up to but not including `abs(b)`, whatever the signs:
// `rem_euclid(-1, 4)` is 3, where `-1 % 4` is -1. It wraps a grid coordinate around a map.
//
// ```jai
// assert(rem_euclid(IVec2.{ -1, 5 }, IVec2.{ 4, 4 }) == IVec2.{ 3, 1 });
// assert(rem_euclid(Vec2.{ -0.5, 2.5 }, Vec2.{ 2, 2 }) == Vec2.{ 1.5, 0.5 });
// ```
rem_euclid :: inline (a: $V/Vec, b: V) -> V #modify {
    return numeric_elements(V, "rem_euclid");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = scalar_rem_euclid(a.#, b.#);");
    return result;
}

// [rem_euclid] with the same divisor for every element.
//
// ```jai
// assert(rem_euclid(IVec2.{ -1, 5 }, 4) == IVec2.{ 3, 1 });
// ```
rem_euclid :: inline (a: $V/Vec, b: V.T) -> V #modify {
    return numeric_elements(V, "rem_euclid");
} {
    return rem_euclid(a, splat(V, b));
}

// The quotient of `a` divided by `b` rounded so that `a == b * div_euclid(a, b) + rem_euclid(a, b)`:
// `div_euclid(-1, 4)` is -1, where `-1 / 4` is 0. It is the cell a coordinate falls in.
//
// ```jai
// assert(div_euclid(IVec2.{ -1, 5 }, IVec2.{ 4, 4 }) == IVec2.{ -1, 1 });
// ```
div_euclid :: inline (a: $V/Vec, b: V) -> V #modify {
    return numeric_elements(V, "div_euclid");
} {
    result: V = ---;
    #insert #run per_lane(V.N, "result.# = scalar_div_euclid(a.#, b.#);");
    return result;
}

// [div_euclid] with the same divisor for every element.
//
// ```jai
// assert(div_euclid(IVec2.{ -1, 5 }, 4) == IVec2.{ -1, 1 });
// ```
div_euclid :: inline (a: $V/Vec, b: V.T) -> V #modify {
    return numeric_elements(V, "div_euclid");
} {
    return div_euclid(a, splat(V, b));
}

// The index of the smallest element; the first one when several are equal.
//
// ```jai
// assert(min_position(Vec3.{ 3, -1, 2 }) == 1);
// ```
min_position :: inline (v: $V/Vec) -> int #modify {
    return numeric_elements(V, "min_position");
} {
    index := 0;
    for 1..V.N - 1 if v.e[it] < v.e[index] index = it;
    return index;
}

// The index of the largest element; the first one when several are equal.
//
// ```jai
// assert(max_position(Vec3.{ 3, -1, 2 }) == 0);
// ```
max_position :: inline (v: $V/Vec) -> int #modify {
    return numeric_elements(V, "max_position");
} {
    index := 0;
    for 1..V.N - 1 if v.e[it] > v.e[index] index = it;
    return index;
}

// The smallest element.
//
// ```jai
// assert(min_element(Vec3.{ 3, -1, 2 }) == -1);
// ```
min_element :: inline (v: $V/Vec) -> V.T #modify {
    return numeric_elements(V, "min_element");
} {
    result := v.x;
    for 1..V.N - 1 result = scalar_min(result, v.e[it]);
    return result;
}

// The largest element.
//
// ```jai
// assert(max_element(Vec3.{ 3, -1, 2 }) == 3);
// ```
max_element :: inline (v: $V/Vec) -> V.T #modify {
    return numeric_elements(V, "max_element");
} {
    result := v.x;
    for 1..V.N - 1 result = scalar_max(result, v.e[it]);
    return result;
}

// The sum of the elements.
//
// ```jai
// assert(element_sum(IVec3.{ 1, 2, 3 }) == 6);
// ```
element_sum :: inline (v: $V/Vec) -> V.T #modify {
    return numeric_elements(V, "element_sum");
} {
    return #insert #run lanes_joined(V.N, "v.#", " + ");
}

// The product of the elements, such as the volume of a box's size.
//
// ```jai
// assert(element_product(IVec3.{ 2, 3, 4 }) == 24);
// ```
element_product :: inline (v: $V/Vec) -> V.T #modify {
    return numeric_elements(V, "element_product");
} {
    return #insert #run lanes_joined(V.N, "v.#", " * ");
}

// Whether every element is finite: not infinite and not NaN.
//
// ```jai
// zero: float = 0.0;
// assert(is_finite(Vec2.{ 1, 2 }) && !is_finite(Vec2.{ 1, 1 / zero }));
// ```
is_finite :: inline (v: $V/Vec) -> bool #modify {
    return numeric_elements(V, "is_finite");
} {
    return #insert #run lanes_joined(V.N, "scalar_is_finite(v.#)", " && ");
}

// Whether any element is NaN.
//
// ```jai
// zero: float = 0.0;
// assert(is_nan(Vec2.{ 1, zero / zero }) && !is_nan(Vec2.ONE));
// ```
is_nan :: inline (v: $V/Vec) -> bool #modify {
    return float_elements(V, "is_nan");
} {
    return #insert #run lanes_joined(V.N, "v.# != v.#", " || ");
}

// Whether every element of `a` is within `epsilon` of `b`'s.
//
// ```jai
// assert(approx_equal(Vec2.{ 1, 2 }, Vec2.{ 1.0001, 2 }, 0.001));
// assert(!approx_equal(Vec2.{ 1, 2 }, Vec2.{ 1.1, 2 }, 0.001));
// ```
approx_equal :: inline (a: $V/Vec, b: V, epsilon: V.T) -> bool #modify {
    return numeric_elements(V, "approx_equal");
} {
    return #insert #run lanes_joined(V.N, "scalar_abs(a.# - b.#) <= epsilon", " && ");
}

// ---- Comparisons and masks ----

// A mask of where `a < b`, element by element.
//
// ```jai
// assert(less(Vec3.{ 1, 5, 3 }, Vec3.{ 2, 2, 3 }) == BVec3.{ true, false, false });
// ```
less :: inline (a: $V/Vec, b: V) -> Vec(V.N, bool) #modify {
    return numeric_elements(V, "less");
} {
    result: Vec(V.N, bool) = ---;
    #insert #run per_lane(V.N, "result.# = a.# < b.#;");
    return result;
}

// A mask of where `a <= b`.
//
// ```jai
// assert(less_eq(Vec2.{ 1, 5 }, Vec2.{ 1, 2 }) == BVec2.{ true, false });
// ```
less_eq :: inline (a: $V/Vec, b: V) -> Vec(V.N, bool) #modify {
    return numeric_elements(V, "less_eq");
} {
    result: Vec(V.N, bool) = ---;
    #insert #run per_lane(V.N, "result.# = a.# <= b.#;");
    return result;
}

// A mask of where `a > b`.
//
// ```jai
// assert(greater(Vec2.{ 1, 5 }, Vec2.{ 1, 2 }) == BVec2.{ false, true });
// ```
greater :: inline (a: $V/Vec, b: V) -> Vec(V.N, bool) #modify {
    return numeric_elements(V, "greater");
} {
    result: Vec(V.N, bool) = ---;
    #insert #run per_lane(V.N, "result.# = a.# > b.#;");
    return result;
}

// A mask of where `a >= b`.
//
// ```jai
// assert(greater_eq(Vec2.{ 1, 5 }, Vec2.{ 1, 2 }) == BVec2.{ true, true });
// ```
greater_eq :: inline (a: $V/Vec, b: V) -> Vec(V.N, bool) #modify {
    return numeric_elements(V, "greater_eq");
} {
    result: Vec(V.N, bool) = ---;
    #insert #run per_lane(V.N, "result.# = a.# >= b.#;");
    return result;
}

// A mask of where `a == b`.
//
// ```jai
// assert(equal(IVec2.{ 1, 2 }, IVec2.{ 1, 3 }) == BVec2.{ true, false });
// ```
equal :: inline (a: $V/Vec, b: V) -> Vec(V.N, bool) {
    result: Vec(V.N, bool) = ---;
    #insert #run per_lane(V.N, "result.# = a.# == b.#;");
    return result;
}

// A mask of where `a != b`.
//
// ```jai
// assert(not_equal(IVec2.{ 1, 2 }, IVec2.{ 1, 3 }) == BVec2.{ false, true });
// ```
not_equal :: inline (a: $V/Vec, b: V) -> Vec(V.N, bool) {
    result: Vec(V.N, bool) = ---;
    #insert #run per_lane(V.N, "result.# = a.# != b.#;");
    return result;
}

// Whether every element of the mask is true.
//
// ```jai
// assert(all(less(Vec2.{ 1, 2 }, Vec2.{ 3, 4 })));
// ```
all :: inline (mask: Vec($N, bool)) -> bool {
    return #insert #run lanes_joined(N, "mask.#", " && ");
}

// Whether any element of the mask is true.
//
// ```jai
// assert(any(BVec3.{ false, true, false }) && !any(BVec3.FALSE));
// ```
any :: inline (mask: Vec($N, bool)) -> bool {
    return #insert #run lanes_joined(N, "mask.#", " || ");
}

// Each element from `if_true` where the mask is true, from `if_false` where it is false.
//
// ```jai
// a := Vec2.{ 1, 5 };
// b := Vec2.{ 3, 2 };
// assert(select(less(a, b), a, b) == min(a, b));
// ```
select :: inline (mask: Vec($N, bool), if_true: $V/Vec, if_false: V) -> V #modify {
    if lane_count(V) != N return false, tprint("Linear: select needs a mask as long as the vectors; % has % elements", short_name(V), lane_count(V));
    return true, "";
} {
    result: V = ---;
    #insert #run per_lane(N, "result.# = ifx mask.# then if_true.# else if_false.#;");
    return result;
}

// Angles: degrees to radians.
//
// ```jai
// assert(approx_equal(radians(180.0), 3.1415927, 1.0e-6));
// ```
radians :: inline (angle: $T) -> T #modify {
    return float_parameter_valid("radians", T);
} {
    return angle * cast(T) (Math.PI64 / 180);
}

// Angles: radians to degrees.
//
// ```jai
// assert(approx_equal(degrees(3.1415927), 180, 1.0e-4));
// ```
degrees :: inline (angle: $T) -> T #modify {
    return float_parameter_valid("degrees", T);
} {
    return angle * cast(T) (180 / Math.PI64);
}

// Whether two scalars are within `epsilon`; the scalar form of the vector [approx_equal].
//
// ```jai
// assert(approx_equal(0.1 + 0.2, 0.3, 1.0e-6));
// ```
approx_equal :: inline (a: $T, b: T, epsilon: T) -> bool #modify {
    return float_parameter_valid("approx_equal", T);
} {
    return scalar_abs(a - b) <= epsilon;
}

#scope_module

// `v` scaled so that its largest element has magnitude 1, which keeps its direction and lets
// products of elements neither overflow nor vanish. A zero or infinite vector is left as it is.
largest_element_to_one :: inline (v: $V/Vec) -> V {
    largest := max_element(abs(v));

    if largest > 0 && largest - largest == 0 return v / largest;
    return v;
}

is_vector_type :: (V: Type) -> bool, string {
    info := cast(*Type_Info) V;
    if info.type == .STRUCT {
        struct_info := cast(*Type_Info_Struct) info;
        if struct_info.polymorph_source_struct == type_info(Vec) return true, "";
    }

    return false, tprint("Linear: % is not a vector type", V);
}

lane_count :: (V: Type) -> int {
    count := 0;

    for struct_members(V) {
        if it.name == "x" || it.name == "y" || it.name == "z" || it.name == "w" count += 1;
    }

    return count;
}

convert_lanes :: (count: int, to: Type, from: Type) -> string {
    if to == from return per_lane(count, "result.# = v.#;");
    if from == bool return per_lane(count, "result.# = ifx v.# then cast(To.T) 1 else cast(To.T) 0;");
    if to == bool return per_lane(count, "result.# = v.# != 0;");
    return per_lane(count, "result.# = cast(To.T) v.#;");
}

swizzle_pattern_valid :: (V: Type, pattern: string) -> bool, string {
    count := lane_count(V);

    if pattern.count < 2 || pattern.count > 4 {
        return false, tprint("Linear: a swizzle pattern has 2 to 4 letters, not \"%\"; for one element use v.x", pattern);
    }

    for pattern {
        lane := swizzle_lane(it);
        if lane < 0 return false, tprint("Linear: swizzle letter '%' in \"%\" is not one of xyzw or rgba", slice(pattern, it_index, 1), pattern);
        if lane >= count return false, tprint("Linear: swizzle letter '%' in \"%\" is past the end of %", slice(pattern, it_index, 1), pattern, short_name(V));
    }

    return true, "";
}

swizzle_lane :: (letter: u8) -> int {
    if letter == #char "x" || letter == #char "r" return 0;
    if letter == #char "y" || letter == #char "g" return 1;
    if letter == #char "z" || letter == #char "b" return 2;
    if letter == #char "w" || letter == #char "a" return 3;

    return -1;
}

swizzle_lanes :: (pattern: string) -> string {
    NAMES :: "xyzw";
    builder: String_Builder;

    for pattern {
        print_to_builder(*builder, "result.% = v.%;\n", slice(NAMES, it_index, 1), slice(NAMES, swizzle_lane(it), 1));
    }

    return builder_to_string(*builder);
}
