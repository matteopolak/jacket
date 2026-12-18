// The scalar procedures and constants. Linear is imported first, so its procedures are the ones an
// unqualified call finds; `B` (Basic) and `M` (Math) are for comparison.
#import "Extensions/Linear";
#import "Basic";
#import "Extensions/Testing";
B :: #import "Basic";
M :: #import "Math";

constants_hold_the_right_values :: () {
    pi, tau, half_pi := PI, TAU, HALF_PI;

    expect(pi == 0h40490FDB && tau == 0h40C90FDB && half_pi == 0h3FC90FDB, "float32 constants, by their bits");
    expect(tau == 2 * pi && half_pi * 2 == pi, "float32 relations");
    expect(DPI == 0h400921FB54442D18 && DTAU == 0h401921FB54442D18 && DHALF_PI == 0h3FF921FB54442D18, "float64 constants, by their bits");
    expect(DTAU == 2 * DPI && DHALF_PI * 2 == DPI, "float64 relations");
    step, double_step := EPSILON, DEPSILON;

    expect(step == 0h34000000 && 1 + step != 1 && 1 + step / 2 == 1, "EPSILON");
    expect(double_step == 0h3CB0000000000000 && 1 + double_step != 1 && 1 + double_step / 2 == 1, "DEPSILON");
    expect(FLOAT_MAX == 0h7F7FFFFF && DFLOAT_MAX == 0h7FEFFFFFFFFFFFFF, "FLOAT_MAX and DFLOAT_MAX, by their bits");
    expect(FLOAT_MAX == M.FLOAT32_MAX && DFLOAT_MAX == M.FLOAT64_MAX, "the same values as Math's");
    expect(cast(float32) DPI == pi && cast(float32) DTAU == tau && cast(float32) DHALF_PI == half_pi, "float32 is the nearest float to float64");
} @test

constants_match_math_where_math_has_them :: () {
    pi, tau := PI, TAU;
    expect(pi == M.PI && tau == M.TAU && DPI == M.PI64 && DTAU == M.TAU64, "PI, TAU and the float64 forms");
} @test

trigonometry_in_both_precisions :: () {
    expect(sin(0.0) == 0 && cos(0.0) == 1 && tan(0.0) == 0, "float32 at zero");
    expect(approx_equal(sin(HALF_PI), 1, 1.0e-7) && approx_equal(cos(PI), -1, 1.0e-7), "float32 quarter and half turn");
    expect(approx_equal(sin(DHALF_PI), 1, 1.0e-15) && approx_equal(cos(DPI), -1, 1.0e-15), "float64 quarter and half turn");
    expect(approx_equal(tan(PI / 4), 1, 1.0e-6) && approx_equal(tan(DPI / 4), 1, 1.0e-15), "tan");
    expect(approx_equal(atan2(1.0, 1.0), PI / 4, 1.0e-6) && approx_equal(atan2(1.0, -1.0), 3 * PI / 4, 1.0e-6), "atan2 quadrants");
    expect(approx_equal(atan2(-1.0, -1.0), -3 * PI / 4, 1.0e-6) && approx_equal(atan2(-1.0, 1.0), -PI / 4, 1.0e-6), "atan2 lower quadrants");
    expect(approx_equal(asin(1.0), HALF_PI, 1.0e-6) && approx_equal(acos(-1.0), PI, 1.0e-6), "asin and acos");
    expect(is_nan(asin(1.5)) && is_nan(acos(-1.5)), "asin and acos outside [-1, 1]");
    expect(approx_equal(atan(1.0), PI / 4, 1.0e-6) && approx_equal(atan(cast(float64) 1), DPI / 4, 1.0e-12), "atan");
} @test

roots_powers_and_logarithms :: () {
    expect(sqrt(9.0) == 3 && sqrt(cast(float64) 16) == 4 && sqrt(0.0) == 0, "sqrt");
    expect(is_nan(sqrt(-1.0)) && is_nan(sqrt(cast(float64) -1)), "sqrt of a negative");
    expect(exp(0.0) == 1 && approx_equal(exp(1.0), 2.7182817, 1.0e-6), "exp");
    expect(log(1.0) == 0 && approx_equal(log(2.7182817), 1, 1.0e-6), "log");
    expect(pow(2.0, 10.0) == 1024 && pow(3.0, 2.0) == 9 && pow(2.0, -2.0) == 0.25, "pow with whole exponents");
    expect(approx_equal(pow(cast(float64) 2, cast(float64) 0.5), sqrt(cast(float64) 2), 1.0e-15), "pow with a half");
    expect(is_nan(pow(-8.0, 0.5)) && pow(-2.0, 3.0) == -8, "pow of a negative");
} @test

rounding :: () {
    expect(floor(1.8) == 1 && floor(-1.2) == -2 && floor(cast(float64) -0.5) == -1, "floor");
    expect(ceil(1.2) == 2 && ceil(-1.8) == -1 && ceil(cast(float64) 0.5) == 1, "ceil");
    expect(round(2.5) == 3 && round(-2.5) == -3 && round(2.4) == 2 && round(cast(float64) 0.5) == 1, "round halves away from zero");
    expect(trunc(1.8) == 1 && trunc(-1.8) == -1 && trunc(cast(float64) -2.9) == -2, "trunc");
    expect(fract(1.25) == 0.25 && fract(-0.25) == 0.75 && fract(cast(float64) 2.5) == 0.5, "fract");
} @test

abs_sign_min_max_clamp_on_floats :: () {
    expect(abs(-2.5) == 2.5 && abs(2.5) == 2.5 && abs(cast(float64) -1) == 1, "abs");
    expect(is_nan(abs(M.FLOAT32_NAN)), "abs of NaN");
    negative_zero := -0.0;

    expect(abs(negative_zero) == 0 && 1 / abs(negative_zero) > 0, "abs of -0.0 is +0.0");
    expect(sign(-3.5) == -1 && sign(0.0) == 0 && sign(7.0) == 1 && sign(cast(float64) -0.25) == -1, "sign");
    expect(min(2.5, -1.0) == -1 && max(2.5, -1.0) == 2.5 && min(cast(float64) 1, 2) == 1, "min and max");
    expect(clamp(-0.5, 0.0, 1.0) == 0 && clamp(1.5, 0.0, 1.0) == 1 && clamp(0.25, 0.0, 1.0) == 0.25, "clamp");
    expect(clamp(5.0, 3.0, 1.0) == 1, "clamp with low above high gives high");
} @test

abs_sign_min_max_clamp_on_integers :: () {
    expect(abs(-9) == 9 && abs(9) == 9 && abs(cast(s8) -3) == 3 && abs(cast(s16) -7) == 7, "abs");
    expect(abs(cast(s64) -5000000000) == 5000000000, "abs of s64");
    expect(sign(-4) == -1 && sign(0) == 0 && sign(4) == 1 && sign(cast(u8) 5) == 1 && sign(cast(u32) 0) == 0, "sign");
    expect(min(3, 7) == 3 && max(3, 7) == 7 && min(cast(u8) 200, cast(u8) 100) == 100, "min and max");
    expect(clamp(15, 0, 10) == 10 && clamp(-5, 0, 10) == 0 && clamp(4, 0, 10) == 4, "clamp");
    expect(clamp(cast(u8) 250, cast(u8) 10, cast(u8) 20) == 20, "clamp of u8");
} @test

integer_arguments_give_integer_results :: () {
    // A typed value keeps its type and is not widened to `float64`. `literal-types.jai` checks the
    // types of bare literals in programs of their own.
    expect(abs(-3) == 3 && type_of(abs(cast(float64) -2.5)) == float64, "abs of a float64");
    s: s32 = -7;

    expect(type_of(abs(s)) == s32 && abs(s) == 7, "abs of s32");
    expect(type_of(abs(cast(s8) -7)) == s8 && type_of(abs(cast(s16) -7)) == s16, "abs of small integers");
    expect(abs(cast(s32) -2147483647) == 2147483647 && abs(cast(s32) 2147483647) == 2147483647, "abs at the largest s32");

    u: u32 = 5;

    expect(type_of(min(u, 3)) == u32 && type_of(max(u, 3)) == u32 && type_of(clamp(u, 1, 4)) == u32, "u32 stays u32");
    expect(min(u, 3) == 3 && max(u, 3) == 5 && clamp(u, 1, 4) == 4 && clamp(u, 6, 9) == 6, "u32 values");
    expect(max(cast(u32) 4000000000, cast(u32) 1) == 4000000000 && min(cast(u32) 4000000000, cast(u32) 1) == 1, "u32 above the s32 range");
    expect(type_of(sign(u)) == u32 && type_of(sign(s)) == s32 && type_of(sign(-3)) == s64 && type_of(sign(-3.5)) == float32, "sign");
    expect(type_of(min(3, 7)) == s64 && type_of(max(cast(s16) 3, cast(s16) 7)) == s16 && type_of(clamp(2.5, 0.0, 1.0)) == float32, "min, max and clamp");
    expect(sign(s) == -1 && sign(u) == 1 && sign(cast(u32) 0) == 0, "sign values");
} @test

scalar_mix_and_recip_follow_the_float_type :: () {
    a, b: float32 = 10, 20;

    expect(type_of(mix(a, b, 0.25)) == float32 && mix(a, b, 0.25) == 12.5, "float32 mix");
    expect(mix(a, b, 0) == a && mix(a, b, 1) == b && mix(a, b, 2) == 30 && mix(a, b, -1) == 0, "mix at the ends and beyond");
    d: float64 = 1;

    expect(type_of(mix(d, 3, 0.5)) == float64 && mix(d, 3, 0.5) == 2, "float64 mix");
    expect(type_of(mix(0, 10, 0.5)) == float32 && mix(0, 10, 0.5) == 5, "mix of literals");
    expect(mix(Vec2.{ 0, 10 }, Vec2.{ 10, 20 }, 0.5) == Vec2.{ 5, 15 }, "the vector mix is still found");
    expect(mix(DVec2.{ 0, 10 }, DVec2.{ 10, 20 }, 0.5) == DVec2.{ 5, 15 }, "the float64 vector mix is still found");
    expect(type_of(recip(4)) == float32 && recip(4) == 0.25 && recip(cast(float64) 8) == 0.125, "recip");
    expect(type_of(recip(d)) == float64 && 1 / recip(0.0) == 0 && recip(Vec2.{ 2, 4 }) == Vec2.{ 0.5, 0.25 }, "recip of zero and of vectors");
} @test

scalars_do_not_hide_the_vector_forms :: () {
    expect(abs(IVec2.{ -3, 4 }) == IVec2.{ 3, 4 } && sign(Vec3.{ -2, 0, 5 }) == Vec3.{ -1, 0, 1 }, "abs and sign");
    expect(min(Vec2.{ 1, 5 }, Vec2.{ 3, 2 }) == Vec2.{ 1, 2 } && max(Vec2.{ 1, 5 }, Vec2.{ 3, 2 }) == Vec2.{ 3, 5 }, "min and max");
    expect(clamp(Vec3.{ -1, 0.5, 2 }, 0, 1) == Vec3.{ 0, 0.5, 1 }, "clamp with scalar limits");
    expect(clamp(Vec2.{ -1, 5 }, Vec2.ZERO, Vec2.ONE) == Vec2.{ 0, 1 }, "clamp with vector limits");
    expect(floor(Vec2.{ 1.5, -1.5 }) == Vec2.{ 1, -2 } && ceil(Vec2.{ 1.5, -1.5 }) == Vec2.{ 2, -1 }, "floor and ceil");
    expect(round(Vec2.{ 2.5, -2.5 }) == Vec2.{ 3, -3 } && trunc(Vec2.{ 1.8, -1.8 }) == Vec2.{ 1, -1 }, "round and trunc");
    expect(is_nan(Vec2.{ 1, M.FLOAT32_NAN }) && !is_nan(Vec2.ONE), "is_nan");
} @test

// ---- Properties: the same bits as Math ----

any_float32 :: (rng: *Rng) -> float32 {
    return cast(float32) (rng_unit(rng) * 200 - 100);
}

any_float64 :: (rng: *Rng) -> float64 {
    return rng_unit(rng) * 200 - 100;
}

// A number in [-1, 1] for asin and acos.
unit_range :: (x: float64) -> float64 {
    return clamp(x / 100, -1, 1);
}

float32_scalars_match_math :: (x: float32, y: float32) {
    expect(sin(x) == M.sin(x) && cos(x) == M.cos(x) && tan(x) == M.tan(x), tprint("trigonometry at %", x));
    expect(atan(x) == M.atan(x) && atan2(x, y) == M.atan2(x, y), tprint("atan at % and %", x, y));
    expect(floor(x) == M.floor(x) && ceil(x) == M.ceil(x), tprint("floor and ceil at %", x));
    expect(abs(x) == M.abs(x) && min(x, y) == B.min(x, y) && max(x, y) == B.max(x, y), tprint("abs, min and max at % and %", x, y));
    expect(clamp(x, -10, 10) == B.clamp(x, -10, 10), tprint("clamp at %", x));
    expect(sqrt(abs(x)) == M.sqrt(M.abs(x)) && is_nan(sqrt(-abs(x) - 1)), tprint("sqrt at %", x));
    expect(exp(x / 10) == M.exp(x / 10) && log(abs(x) + 0.5) == M.log(M.abs(x) + 0.5), tprint("exp and log at %", x));
    expect(pow(abs(x) + 0.5, y / 20) == M.pow(M.abs(x) + 0.5, y / 20) && pow(x, 3) == M.pow(x, 3), tprint("pow at % and %", x, y));

    u := cast(float32) unit_range(x);

    expect(asin(u) == M.asin(u) && acos(u) == M.acos(u), tprint("asin and acos at %", u));
} @test @property(500) @generate(any_float32)

float64_scalars_match_math :: (x: float64, y: float64) {
    expect(sin(x) == M.sin(x) && cos(x) == M.cos(x) && tan(x) == M.tan(x), tprint("trigonometry at %", x));
    expect(atan(x) == M.atan(x) && atan2(x, y) == M.atan2(x, y), tprint("atan at % and %", x, y));
    expect(floor(x) == M.floor(x) && ceil(x) == M.ceil(x), tprint("floor and ceil at %", x));
    expect(abs(x) == M.abs(x) && min(x, y) == B.min(x, y) && max(x, y) == B.max(x, y), tprint("abs, min and max at % and %", x, y));
    expect(clamp(x, -10, 10) == B.clamp(x, -10, 10), tprint("clamp at %", x));
    expect(sqrt(abs(x)) == M.sqrt(M.abs(x)), tprint("sqrt at %", x));
    expect(exp(x / 10) == M.exp(x / 10) && log(abs(x) + 0.5) == M.log(M.abs(x) + 0.5), tprint("exp and log at %", x));
    expect(pow(abs(x) + 0.5, y / 20) == M.pow(M.abs(x) + 0.5, y / 20) && pow(x, 3) == M.pow(x, 3), tprint("pow at % and %", x, y));

    u := unit_range(x);

    expect(asin(u) == M.asin(u) && acos(u) == M.acos(u), tprint("asin and acos at %", u));
} @test @property(500) @generate(any_float64)

float_scalars_have_their_defining_identities :: (x: float32, y: float64) {
    expect(approx_equal(sin(x) * sin(x) + cos(x) * cos(x), 1, 1.0e-6), tprint("sin^2 + cos^2 at %", x));
    expect(approx_equal(sin(y) * sin(y) + cos(y) * cos(y), 1, 1.0e-14), tprint("sin^2 + cos^2 at %", y));
    expect(fract(x) >= 0 && fract(x) <= 1 && approx_equal(floor(x) + fract(x), x, 1.0e-4), tprint("fract at %", x));
    expect(trunc(x) == ifx x < 0 then ceil(x) else floor(x), tprint("trunc at %", x));
    expect(abs(round(x) - x) <= 0.5, tprint("round at %", x));
    expect(sqrt(y * y) == abs(y), tprint("sqrt(y * y) at %", y));
} @test @property(300) @generate(any_float32) @generate(any_float64)

any_s32 :: (rng: *Rng) -> s32 {
    return cast(s32) rng_range(rng, -100000, 100000);
}

integer_scalars_match_the_plain_expressions :: (a: s32, b: s32) {
    expect(abs(a) == (ifx a < 0 then -a else a), tprint("abs %", a));
    expect(sign(a) == cast(s32) (ifx a < 0 then -1 else ifx a > 0 then 1 else 0), tprint("sign %", a));
    expect(min(a, b) == (ifx a < b then a else b) && max(a, b) == (ifx a > b then a else b), tprint("min and max of % and %", a, b));
    expect(clamp(a, -1000, 1000) == min(max(a, -1000), 1000), tprint("clamp %", a));
} @test @property(300) @generate(any_s32)
