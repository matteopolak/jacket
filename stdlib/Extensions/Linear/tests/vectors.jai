// Translated from glam's tests (github.com/bitshifter/glam-rs, MIT OR Apache-2.0; license texts in
// ../LICENSE-glam-MIT and ../LICENSE-glam-APACHE), adapted to this API.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Math";

VEC_EPS :: 1.0e-6;

// Builds a V from whole numbers whatever its element type.
v3 :: ($V: Type, x: int, y: int, z: int) -> V {
    return .{ cast(V.T) x, cast(V.T) y, cast(V.T) z };
}

// The tests every numeric 3-element vector shares.
numeric_basics :: ($V: Type) {
    a := v3(V, 3, 5, 1);
    b := v3(V, 4, 2, 6);

    expect(min(a, b) == v3(V, 3, 2, 1) && min(b, a) == v3(V, 3, 2, 1), tprint("% min", V));
    expect(max(a, b) == v3(V, 4, 5, 6) && max(b, a) == v3(V, 4, 5, 6), tprint("% max", V));

    low := v3(V, 1, 3, 3);
    high := v3(V, 6, 8, 8);

    expect(clamp(v3(V, 0, 0, 0), low, high) == v3(V, 1, 3, 3), "clamp 0");
    expect(clamp(v3(V, 2, 2, 2), low, high) == v3(V, 2, 3, 3), "clamp 2");
    expect(clamp(v3(V, 4, 5, 5), low, high) == v3(V, 4, 5, 5), "clamp 4");
    expect(clamp(v3(V, 6, 6, 6), low, high) == v3(V, 6, 6, 6), "clamp 6");
    expect(clamp(v3(V, 7, 7, 7), low, high) == v3(V, 6, 7, 7), "clamp 7");
    expect(clamp(v3(V, 9, 9, 9), low, high) == v3(V, 6, 8, 8), "clamp 9");

    expect(min_element(v3(V, 1, 2, 3)) == 1 && min_element(v3(V, 3, 1, 2)) == 1 && min_element(v3(V, 2, 3, 1)) == 1, "min_element");
    expect(max_element(v3(V, 1, 2, 3)) == 3 && max_element(v3(V, 3, 1, 2)) == 3 && max_element(v3(V, 2, 3, 1)) == 3, "max_element");

    s := v3(V, 2, 3, 5);

    expect(element_sum(s) == 10 && element_product(s) == 30, "sum product");

    e := extend(v3(V, 1, 2, 3), 4);

    expect(e.w == 4 && convert(V, truncate(e)) == v3(V, 1, 2, 3), "extend truncate");

    // Operators, against plain element arithmetic.
    p := v3(V, 2, 4, 8);
    q := v3(V, 1, 2, 4);

    expect(p + q == v3(V, 3, 6, 12) && p - q == q && p * q == v3(V, 2, 8, 32) && p / q == v3(V, 2, 2, 2), "vector ops");
    expect(p + 1 == v3(V, 3, 5, 9) && 1 + p == v3(V, 3, 5, 9), "scalar add");
    expect(p - 1 == v3(V, 1, 3, 7) && 8 - p == v3(V, 6, 4, 0), "scalar sub");
    expect(p * 2 == v3(V, 4, 8, 16) && 2 * p == v3(V, 4, 8, 16), "scalar mul");
    expect(p / 2 == q && 8 / p == v3(V, 4, 2, 1), "scalar div");

    m := p;
    m += q;
    m -= q;
    m *= 2;
    m /= 2;
    expect(m == p, "compound assignment");
    m[1] = 9;
    expect(m.y == 9 && m.e[1] == 9 && m[1] == 9, "indexing");

    expect(dot(v3(V, 1, 2, 3), v3(V, 4, 5, 6)) == 32, "dot");
    expect(less(a, b) == BVec3.{ true, false, true } && greater_eq(a, b) == BVec3.{ false, true, false }, "comparisons");
    expect(equal(a, a) == BVec3.TRUE && not_equal(a, b) == BVec3.TRUE, "equal");
    expect(select(less(a, b), a, b) == min(a, b), "select");
}

numeric_basics :: () {
    numeric_basics(Vec3);
    numeric_basics(Vec3A);
    numeric_basics(DVec3);
    numeric_basics(IVec3);
    numeric_basics(UVec3);
} @test

float_basics :: ($V: Type) {
    T :: V.T;
    x := V.X;
    y := V.Y;
    z := V.Z;

    expect(cross(z, x) == y && cross(x, y) == z, "cross");
    expect(length(-2 * x) == 2 && length(3 * y) == 3 && length(-4 * z) == 4, "length");
    expect(distance(x, y) == sqrt(cast(T) 2), "distance");
    expect(distance(3 * x, -4 * y) == 5 && distance(-5 * z, 12 * y) == 13, "distance");
    expect(normalize(2 * x) == x, "normalize");
    expect(length(v3(V, 2, 3, 4)) == sqrt(cast(T) 29), "length 29");
    expect(is_normalized(normalize(v3(V, 2, 3, 4))), "is_normalized");
    expect(approx_equal(v3(V, 2, 3, 4) / sqrt(cast(T) 29), normalize(v3(V, 2, 3, 4)), VEC_EPS), "normalize 29");
    expect(normalize_or_zero(V.ZERO) == V.ZERO && normalize_or(V.ZERO, V.Y) == V.Y, "zero fallback");

    // Sign, abs and NaN handling.
    expect(sign(v3(V, -2, 0, 5)) == v3(V, -1, 0, 1) && abs(v3(V, -2, 0, 5)) == v3(V, 2, 0, 5), "sign abs");
    nan := V.{ 0, 0, 0 };
    nan.y = cast(T) FLOAT64_NAN;
    expect(is_nan(nan) && !is_finite(nan) && is_finite(V.ONE) && !is_nan(V.ONE), "nan");

    // glam's round: halves go away from zero.
    expect(round(V.{ 1.35, 0, 0 }).x == 1 && round(V.{ 0, 1.5, 0 }).y == 2 && round(V.{ 0, 0, -15.5 }).z == -16, "round");
    expect(round(V.{ 0, 21.1, 0 }).y == 21 && round(V.{ 0, 11.123, 0 }).y == 11 && round(V.{ 0, 11.499, 0 }).y == 11, "round down");
    expect(round(V.{ 0.5, -0.5, 2.5 }) == V.{ 1, -1, 3 } && round(V.{ -2.5, 3.5, -3.5 }) == V.{ -3, 4, -4 }, "round halves");
    expect(floor(V.{ 1.35, 1.5, -1.5 }) == V.{ 1, 1, -2 } && ceil(V.{ 1.35, 1.5, -1.5 }) == V.{ 2, 2, -1 }, "floor ceil");
    expect(trunc(V.{ 1.35, 1.5, -1.5 }) == V.{ 1, 1, -1 }, "trunc");
    expect(approx_equal(fract(V.{ 1.35, 1.5, -1.5 }), V.{ 0.35, 0.5, 0.5 }, VEC_EPS), tprint("fract: %", fract(V.{ 1.35, 1.5, -1.5 })));
    expect(approx_equal(fract(V.{ -200000.125, 1000000.125, 1000.9 }), V.{ 0.875, 0.125, 0.9 }, 0.002), "fract of large values");

    v0 := V.{ -1, -1, -1 };
    v1 := V.{ 1, 1, 1 };

    expect(approx_equal(v0, mix(v0, v1, 0), VEC_EPS) && approx_equal(v1, mix(v0, v1, 1), VEC_EPS) && approx_equal(V.ZERO, mix(v0, v1, 0.5), VEC_EPS), "mix");

    expect(project(V.{ 1, 0, 1 }, V.{ 0, 0, 2 }) == V.{ 0, 0, 1 } && reject(V.{ 1, 0, 1 }, V.{ 0, 0, 2 }) == V.{ 1, 0, 0 }, "project reject");
    expect(approx_equal(reflect(V.{ 1, -1, 1 }, V.Y), V.ONE, VEC_EPS), "reflect");

    incident := normalize(V.NEG_ONE);

    expect(approx_equal(refract(incident, normalize(V.ONE), 0.5), incident, VEC_EPS), "refract head on");
    expect(approx_equal(refract(normalize(V.{ 1, -1, 0 }), V.Y, 1.5), V.ZERO, VEC_EPS), "total internal reflection");

    third :: PI / 3;

    expect(approx_equal(angle_between(V.{ 1, 0, 1 }, V.{ 1, 1, 0 }), third, VEC_EPS), "angle 1");
    expect(approx_equal(angle_between(V.{ 10, 0, 10 }, V.{ 5, 5, 0 }), third, VEC_EPS), "angle 2");
    expect(approx_equal(angle_between(V.{ -1, 0, -1 }, V.{ 1, -1, 0 }), 2 * third, VEC_EPS), "angle 3");

    expect(clamp_length(V.{ 12, 16, 0 }, 7, 10) == V.{ 6, 8, 0 }, "clamp_length long");
    expect(clamp_length(V.{ 2, 1, 0 }, 0.5, 5) == V.{ 2, 1, 0 }, "clamp_length middle");
    expect(approx_equal(clamp_length(V.{ 0.6, 0.8, 0 }, 10, 20), V.{ 6, 8, 0 }, 1.0e-5), "clamp_length short");

    for raw: Vec3.[.{ 1, 0, 0 }, .{ 0, 1, 0 }, .{ 0, 0, 1 }, .{ -1, 2, 3 }, .{ 0.1, -0.2, 0.3 }, .{ 1, 1, 1 }, .{ -4, 5, 0.0001 }] {
        n := normalize(convert(V, raw));
        p := any_perpendicular(n);
        expect(is_normalized(p) && abs(dot(n, p)) < 2 * VEC_EPS, tprint("any_perpendicular of %: %", n, p));
    }
}

float_basics :: () {
    float_basics(Vec3);
    float_basics(Vec3A);
    float_basics(DVec3);
} @test

two_dimensional_angles :: () {
    expect(perp(Vec2.X) == Vec2.Y && perp_dot(Vec2.X, Vec2.Y) == 1, "perp");
    expect(approx_equal(from_angle(Vec2, PI), Vec2.NEG_X, VEC_EPS), "from_angle");
    expect(approx_equal(rotate(Vec2.{ 1, 1 }, PI / 2), Vec2.{ -1, 1 }, VEC_EPS), "rotate");
    expect(approx_equal(signed_angle(Vec2.X, Vec2.Y), PI / 2, VEC_EPS) && approx_equal(signed_angle(Vec2.Y, Vec2.X), -PI / 2, VEC_EPS), "signed_angle");
    expect(approx_equal(angle_between(Vec2.{ 1, 0 }, Vec2.{ 1, 1 }), PI / 4, VEC_EPS), "angle_between");
} @test

masks :: () {
    expect(!any(BVec3.{ false, false, false }) && any(BVec3.{ true, false, false }) && any(BVec3.{ false, false, true }), "any");
    expect(!all(BVec3.{ true, true, false }) && all(BVec3.{ true, true, true }), "all");
    expect(BVec4.TRUE == BVec4.{ true, true, true, true } && BVec2.FALSE == BVec2.{}, "constants");

    a := Vec4.{ 1, 2, 3, 4 };
    b := Vec4.{ 4, 3, 2, 1 };

    expect(select(BVec4.{ true, false, true, false }, a, b) == Vec4.{ 1, 3, 3, 1 }, "select");
    expect(less_eq(a, b) == BVec4.{ true, true, false, false } && greater(a, b) == BVec4.{ false, false, true, true }, "comparisons");
} @test

constants_and_layout :: () {
    expect(Vec3.ZERO == .{ 0, 0, 0 } && Vec3.ONE == .{ 1, 1, 1 } && Vec3.NEG_ONE == .{ -1, -1, -1 }, "zero one");
    expect(Vec3.X == .{ 1, 0, 0 } && Vec3.Y == .{ 0, 1, 0 } && Vec3.Z == .{ 0, 0, 1 } && Vec4.W == .{ 0, 0, 0, 1 }, "axes");
    expect(Vec3.NEG_X == .{ -1, 0, 0 } && IVec2.NEG_Y == .{ 0, -1 }, "negative axes");
    expect(UVec3.MAX == .{ 0xffff_ffff, 0xffff_ffff, 0xffff_ffff } && IVec2.MIN.x == -0x8000_0000, "integer bounds");
    expect(Vec2.MAX.x == FLOAT32_MAX && Vec2.MIN.x == -FLOAT32_MAX, "float bounds");

    expect(size_of(Vec2) == 8 && size_of(Vec3) == 12 && size_of(Vec4) == 16, "float32 sizes");
    expect(size_of(Vec3A) == 16 && align_of(Vec3A) == 16 && align_of(Vec4) == 16, "aligned forms");
    expect(size_of(DVec3) == 24 && size_of(IVec3) == 12 && size_of(BVec3) == 3, "other sizes");

    a: Vec3A;
    a = convert(Vec3A, Vec3.{ 1, 2, 3 });
    expect(convert(Vec3, a) == Vec3.{ 1, 2, 3 }, "Vec3A round trip");
} @test

conversions_and_swizzles :: () {
    expect(convert(IVec3, Vec3.{ 1.9, -1.9, 0.5 }) == IVec3.{ 1, -1, 0 }, "float to int");
    expect(convert(DVec2, IVec2.{ 3, -4 }) == DVec2.{ 3, -4 }, "int to float64");
    expect(convert(BVec3, IVec3.{ 0, 2, -1 }) == BVec3.{ false, true, true }, "number to bool");
    expect(convert(UVec2, BVec2.{ true, false }) == UVec2.{ 1, 0 }, "bool to number");

    v := Vec4.{ 1, 2, 3, 4 };

    expect(swizzle(v, "wzyx") == Vec4.{ 4, 3, 2, 1 }, "wzyx");
    expect(swizzle(v, "xx") == Vec2.{ 1, 1 } && swizzle(v, "zyx") == Vec3.{ 3, 2, 1 }, "shorter");
    expect(swizzle(Vec2.{ 5, 6 }, "yxyx") == Vec4.{ 6, 5, 6, 5 }, "longer");
    expect(swizzle(v, "rgb") == Vec3.{ 1, 2, 3 } && swizzle(v, "abgr") == Vec4.{ 4, 3, 2, 1 }, "colour letters");
    expect(swizzle(IVec3.{ 7, 8, 9 }, "zx") == IVec2.{ 9, 7 }, "integers");
} @test

printing :: () {
    expect(tprint("%", Vec3.{ 1, 2, 3 }) == "{1, 2, 3}", tprint("Vec3 prints as %", Vec3.{ 1, 2, 3 }));
    expect(tprint("%", IVec2.{ -1, 4 }) == "{-1, 4}", "IVec2");
} @test

angles_of_very_long_and_very_short_vectors :: () {
    for scale: float32.[1.0e-30, 1.0e-23, 1, 1.0e10, 1.0e30] {
        x := Vec3.X * scale;
        y := Vec3.Y * scale;
        diagonal := (Vec3.X + Vec3.Y) * scale;

        expect(angle_between(x, x) == 0, tprint("parallel at %", scale));
        expect(approx_equal(angle_between(x, y), PI / 2, VEC_EPS), tprint("square at %: %", scale, angle_between(x, y)));
        expect(approx_equal(angle_between(x, diagonal), PI / 4, VEC_EPS), tprint("45 degrees at %: %", scale, angle_between(x, diagonal)));
        expect(approx_equal(signed_angle(Vec2.Y * scale, Vec2.X * scale), -PI / 2, VEC_EPS), tprint("signed at %", scale));
        expect(approx_equal(signed_angle(Vec2.X * scale, (Vec2.X + Vec2.Y) * scale), PI / 4, VEC_EPS), tprint("signed 45 at %", scale));
    }

    expect(approx_equal(angle_between(DVec3.X * 1.0e200, DVec3.Y * 1.0e-200), cast(float64) PI / 2, 1.0e-6), "float64");
    expect(signed_angle(Vec2.ZERO, Vec2.X) == 0, "a zero vector");
} @test

turning_short_and_float64_vectors_keeps_to_their_plane :: () {
    for scale: float32.[1.0e-30, 1.0e-4, 1, 1.0e10] {
        turned := rotate_towards(Vec3.X * scale, Vec3.Y * scale, 0.25);

        expect(approx_equal(turned / scale, Vec3.{ cos(cast(float32) 0.25), sin(cast(float32) 0.25), 0 }, 1.0e-6), tprint("at %: %", scale, turned / scale));
    }

    a := DVec3.X;
    b := normalize(DVec3.{ 1, 0, 1.0e-7 });
    turned := rotate_towards(a, b, 1);

    expect(approx_equal(turned, b, 1.0e-12), tprint("float64: %", turned));
} @test
