// Scalar math, so `#import "Extensions/Linear"` is all a game needs: the constants, trigonometry,
// roots, rounding and the comparisons that go with vectors. Each procedure takes a `float32` or a
// `float64` and returns the same type, apart from [abs], [sign], [min], [max] and [clamp], which
// also take integers.
//
// A program that imports `Math` as well can call any of these without qualifying it: for the same
// arguments both modules compute the same bits, so it does not matter which one a call finds.

// ---- Constants ----

// Half a turn in radians, as a `float32`: the nearest `float32` to pi. `DPI` is the `float64` one.
//
// ```jai
// assert(approx_equal(PI, 3.1415927, 1.0e-7) && approx_equal(cos(PI), -1, 1.0e-6));
// assert(approx_equal(DPI, 3.141592653589793, 1.0e-15));
// ```
PI :: cast(float32) 3.14159265358979323846;
DPI :: 3.14159265358979323846;

// A full turn in radians: `2 * PI`. `DTAU` is the `float64` one.
//
// ```jai
// assert(approx_equal(TAU, 2 * PI, 1.0e-6) && DTAU == 2 * DPI);
// assert(approx_equal(radians(360.0), TAU, 1.0e-6));
// ```
TAU :: cast(float32) 6.28318530717958647692;
DTAU :: 6.28318530717958647692;

// A quarter turn in radians: `PI / 2`. `DHALF_PI` is the `float64` one.
//
// ```jai
// assert(approx_equal(HALF_PI, PI / 2, 1.0e-6) && DHALF_PI == DPI / 2);
// assert(approx_equal(sin(HALF_PI), 1, 1.0e-7));
// ```
HALF_PI :: cast(float32) 1.57079632679489661923;
DHALF_PI :: 1.57079632679489661923;

// The gap between 1 and the next larger float: a tolerance for `float32` values near 1, as in
// `approx_equal(a, b, EPSILON * 8)`. `DEPSILON` is the `float64` one.
//
// ```jai
// step := EPSILON;
// assert(1 + step > 1 && 1 + step / 2 == 1);
// assert(approx_equal(DEPSILON, 2.220446049250313e-16, 1.0e-30));
// ```
EPSILON :: cast(float32) 1.1920928955078125e-7;
DEPSILON :: 2.220446049250313080847263336181640625e-16;

// ---- Trigonometry ----

// The sine of `x` radians.
//
// ```jai
// assert(sin(0.0) == 0 && approx_equal(sin(HALF_PI), 1, 1.0e-7));
// ```
sin :: (x: float32) -> float32 #intrinsic;

// The sine of `x` radians, as a `float64`.
//
// ```jai
// assert(sin(cast(float64) 0) == 0 && approx_equal(sin(DHALF_PI), 1, 1.0e-15));
// ```
sin :: (x: float64) -> float64 #intrinsic;

// The cosine of `x` radians.
//
// ```jai
// assert(cos(0.0) == 1 && approx_equal(cos(PI), -1, 1.0e-7));
// ```
cos :: (x: float32) -> float32 #intrinsic;

// The cosine of `x` radians, as a `float64`.
//
// ```jai
// assert(cos(cast(float64) 0) == 1 && approx_equal(cos(DPI), -1, 1.0e-15));
// ```
cos :: (x: float64) -> float64 #intrinsic;

// The tangent of `x` radians: `sin(x) / cos(x)`. Large near odd multiples of `HALF_PI`.
//
// ```jai
// assert(tan(0.0) == 0 && approx_equal(tan(PI / 4), 1, 1.0e-6));
// ```
tan :: inline (x: float32) -> float32 {
    return sin(x) / cos(x);
}

// The tangent of `x` radians, as a `float64`.
//
// ```jai
// assert(approx_equal(tan(DPI / 4), 1, 1.0e-15));
// ```
tan :: inline (x: float64) -> float64 {
    return sin(x) / cos(x);
}

// The angle in `[-HALF_PI, HALF_PI]` whose sine is `x`. An `x` outside `[-1, 1]` gives NaN.
//
// ```jai
// assert(approx_equal(asin(1.0), HALF_PI, 1.0e-6) && is_nan(asin(2.0)));
// ```
asin :: (x: float32) -> float32 {
    return Impl.asin(x);
}

// The angle in `[-DHALF_PI, DHALF_PI]` whose sine is `x`, as a `float64`.
//
// ```jai
// assert(approx_equal(asin(cast(float64) 1), DHALF_PI, 1.0e-12));
// ```
asin :: (x: float64) -> float64 {
    return Impl.asin(x);
}

// The angle in `[0, PI]` whose cosine is `x`. An `x` outside `[-1, 1]` gives NaN.
//
// ```jai
// assert(approx_equal(acos(-1.0), PI, 1.0e-6) && is_nan(acos(2.0)));
// ```
acos :: (x: float32) -> float32 {
    return Impl.acos(x);
}

// The angle in `[0, DPI]` whose cosine is `x`, as a `float64`.
//
// ```jai
// assert(approx_equal(acos(cast(float64) -1), DPI, 1.0e-12));
// ```
acos :: (x: float64) -> float64 {
    return Impl.acos(x);
}

// The angle in `(-HALF_PI, HALF_PI)` whose tangent is `x`.
//
// ```jai
// assert(approx_equal(atan(1.0), PI / 4, 1.0e-6));
// ```
atan :: (x: float32) -> float32 {
    return Impl.atan(x);
}

// The angle in `(-DHALF_PI, DHALF_PI)` whose tangent is `x`, as a `float64`.
//
// ```jai
// assert(approx_equal(atan(cast(float64) 1), DPI / 4, 1.0e-12));
// ```
atan :: (x: float64) -> float64 {
    return Impl.atan(x);
}

// The angle of the point `(x, y)` from the positive X axis, in `[-PI, PI]`; note that `y` comes
// first. The signs of both pick the quadrant, so `atan2(1, -1)` is three quarters of a half turn.
//
// ```jai
// assert(approx_equal(atan2(1.0, 1.0), PI / 4, 1.0e-6));
// assert(approx_equal(atan2(1.0, -1.0), 3 * PI / 4, 1.0e-6));
// assert(atan2(0.0, 1.0) == 0);
// ```
atan2 :: (y: float32, x: float32) -> float32 {
    return Impl.atan2(y, x);
}

// The angle of the point `(x, y)` from the positive X axis, as a `float64`.
//
// ```jai
// assert(approx_equal(atan2(cast(float64) -1, cast(float64) 0), -DHALF_PI, 1.0e-12));
// ```
atan2 :: (y: float64, x: float64) -> float64 {
    return Impl.atan2(y, x);
}

// ---- Roots, powers and logarithms ----

// The square root of `x`, correctly rounded. A negative `x` gives NaN.
//
// ```jai
// assert(sqrt(9.0) == 3 && is_nan(sqrt(-1.0)));
// ```
sqrt :: (x: float32) -> float32 #intrinsic;

// The square root of `x`, as a `float64`.
//
// ```jai
// assert(sqrt(cast(float64) 2) == 1.4142135623730951);
// ```
sqrt :: (x: float64) -> float64 #intrinsic;

// `e` raised to `x`. The `float32` form computes in `float64` and rounds once.
//
// ```jai
// assert(exp(0.0) == 1 && approx_equal(exp(1.0), 2.7182817, 1.0e-6));
// ```
exp :: (x: float32) -> float32 {
    return Impl.exp(x);
}

// `e` raised to `x`, as a `float64`.
//
// ```jai
// assert(approx_equal(exp(cast(float64) 1), 2.718281828459045, 1.0e-12));
// ```
exp :: (x: float64) -> float64 {
    return Impl.exp(x);
}

// The natural logarithm of `x`. Zero gives negative infinity and a negative `x` gives NaN.
//
// ```jai
// assert(log(1.0) == 0 && approx_equal(log(2.7182817), 1, 1.0e-6));
// ```
log :: (x: float32) -> float32 {
    return Impl.log(x);
}

// The natural logarithm of `x`, as a `float64`.
//
// ```jai
// assert(approx_equal(log(cast(float64) 10), 2.302585092994046, 1.0e-12));
// ```
log :: (x: float64) -> float64 {
    return Impl.log(x);
}

// `x` raised to `power`. A whole `power` multiplies repeatedly, so `pow(x, 2)` is exactly `x * x`;
// a negative `x` with a fractional `power` gives NaN.
//
// ```jai
// assert(pow(2.0, 10.0) == 1024 && pow(3.0, 2.0) == 9 && pow(2.0, -1.0) == 0.5);
// assert(is_nan(pow(-8.0, 0.5)));
// ```
pow :: (x: float32, power: float32) -> float32 {
    return Impl.pow(x, power);
}

// `x` raised to `power`, as a `float64`.
//
// ```jai
// assert(approx_equal(pow(cast(float64) 2, cast(float64) 0.5), sqrt(cast(float64) 2), 1.0e-15));
// ```
pow :: (x: float64, power: float64) -> float64 {
    return Impl.pow(x, power);
}

// ---- Rounding ----

// The largest whole number not above `x`: `floor(-1.5)` is -2.
//
// ```jai
// assert(floor(1.8) == 1 && floor(-1.2) == -2);
// ```
floor :: (x: float32) -> float32 #intrinsic;

// The largest whole number not above `x`, as a `float64`.
//
// ```jai
// assert(floor(cast(float64) -0.5) == -1);
// ```
floor :: (x: float64) -> float64 #intrinsic;

// The smallest whole number not below `x`: `ceil(-1.5)` is -1.
//
// ```jai
// assert(ceil(1.2) == 2 && ceil(-1.8) == -1);
// ```
ceil :: (x: float32) -> float32 #intrinsic;

// The smallest whole number not below `x`, as a `float64`.
//
// ```jai
// assert(ceil(cast(float64) 0.5) == 1);
// ```
ceil :: (x: float64) -> float64 #intrinsic;

// The whole number nearest `x`, halves away from zero: `round(2.5)` is 3 and `round(-2.5)` is -3.
//
// ```jai
// assert(round(2.5) == 3 && round(-2.5) == -3 && round(2.4) == 2);
// ```
round :: (x: float32) -> float32 #intrinsic;

// The whole number nearest `x`, as a `float64`.
//
// ```jai
// assert(round(cast(float64) 0.5) == 1);
// ```
round :: (x: float64) -> float64 #intrinsic;

// `x` without its fraction, rounding toward zero: `trunc(-1.8)` is -1.
//
// ```jai
// assert(trunc(1.8) == 1 && trunc(-1.8) == -1);
// ```
trunc :: (x: float32) -> float32 #intrinsic;

// `x` without its fraction, as a `float64`.
//
// ```jai
// assert(trunc(cast(float64) -2.9) == -2);
// ```
trunc :: (x: float64) -> float64 #intrinsic;

// The part of `x` above its floor, `x - floor(x)`: `fract(-0.25)` is 0.75, which is not the digits
// after the decimal point. It is in `[0, 1)` except that a tiny negative `x` rounds to 1.
//
// ```jai
// assert(fract(1.25) == 0.25 && fract(-0.25) == 0.75);
// ```
fract :: inline (x: float32) -> float32 {
    return x - floor(x);
}

// The part of `x` above its floor, as a `float64`.
//
// ```jai
// assert(fract(cast(float64) 2.5) == 0.5);
// ```
fract :: inline (x: float64) -> float64 {
    return x - floor(x);
}

// ---- Interpolation and reciprocals ----

// The value `t` of the way from `a` to `b`: `a + (b - a) * t`. `t` outside `0..1` extrapolates. The
// vector [mix] works the same way on each element; the name follows GLSL, so it never competes with
// `Math`'s `lerp`.
//
// ```jai
// assert(mix(10.0, 20.0, 0.25) == 12.5 && mix(0.0, 8.0, 1.5) == 12);
// ```
mix :: inline (a: float32, b: float32, t: float32) -> float32 {
    return a + (b - a) * t;
}

// The value `t` of the way from `a` to `b`, as a `float64`.
//
// ```jai
// assert(mix(cast(float64) 1, cast(float64) 3, 0.5) == 2);
// ```
mix :: inline (a: float64, b: float64, t: float64) -> float64 {
    return a + (b - a) * t;
}

// `1 / x`. Zero gives infinity.
//
// ```jai
// assert(recip(4.0) == 0.25 && 1 / recip(0.0) == 0 && !is_nan(recip(0.0)));
// ```
recip :: inline (x: float32) -> float32 {
    return 1 / x;
}

// `1 / x`, as a `float64`.
//
// ```jai
// assert(recip(cast(float64) 8) == 0.125);
// ```
recip :: inline (x: float64) -> float64 {
    return 1 / x;
}

// ---- Comparisons ----

// The distance of `x` from zero, as the same type: a float, or a signed integer. A float's sign
// bit is cleared, so `abs(-0.0)` is `0` and NaN stays NaN. An integer's most negative value has no
// positive twin and stays as it is. A bare literal takes its default type: `abs(-3)` is an `s64`
// and `abs(-2.5)` a `float32`.
//
// An unsigned integer is a compile error: its value is already its distance from zero, and
// `abs(a - b)` on two unsigned values wraps around before `abs` sees it. Subtract the smaller
// from the larger, or convert to a signed type first.
//
// ```jai
// assert(abs(-2.5) == 2.5 && abs(cast(float64) -1) == 1 && abs(cast(float64) -0.5) == 0.5);
// n: s32 = -9;
// assert(abs(n) == 9 && abs(-4) == 4 && abs(cast(s8) -3) == 3 && abs(cast(s16) 7) == 7);
// ```
abs :: inline (x: $T) -> T #modify {
    return number_scalar(T, "abs");
} {
    #if #run type_is_float(T) {
        return Math.abs(x);
    } else #if #run type_is_signed(T) {
        return ifx x < 0 then -x else x;
    } else {
        #assert false "Linear: abs of an unsigned integer is the integer itself; convert it to a signed type if the sign matters";
        return x;
    }
}

// -1, 0 or 1 by the sign of `x`. Zero and NaN stay as they are, and an unsigned integer gives 0 or 1.
//
// ```jai
// assert(sign(-3.5) == -1 && sign(0.0) == 0 && sign(8) == 1 && sign(cast(u8) 5) == 1);
// ```
sign :: inline (x: $T) -> T #modify {
    return number_scalar(T, "sign");
} {
    return scalar_sign(x);
}

// The smaller of `a` and `b`; `a` when they are equal or either is NaN.
//
// ```jai
// assert(min(3, 7) == 3 && min(2.5, -1.0) == -1);
// ```
min :: inline (a: $T, b: T) -> T #modify {
    return number_scalar(T, "min");
} {
    return ifx a < b then a else b;
}

// The larger of `a` and `b`; `b` when they are equal or either is NaN.
//
// ```jai
// assert(max(3, 7) == 7 && max(2.5, -1.0) == 2.5);
// ```
max :: inline (a: $T, b: T) -> T #modify {
    return number_scalar(T, "max");
} {
    return ifx a > b then a else b;
}

// `x` limited to `low..high`. With `low` above `high` the result is `high`.
//
// ```jai
// assert(clamp(15, 0, 10) == 10 && clamp(-0.5, 0.0, 1.0) == 0 && clamp(4, 0, 10) == 4);
// ```
clamp :: inline (x: $T, low: T, high: T) -> T #modify {
    return number_scalar(T, "clamp");
} {
    return min(max(x, low), high);
}

// Whether a float is NaN, the one value that is not equal to itself.
//
// ```jai
// assert(is_nan(sqrt(-1.0)) && !is_nan(1.0));
// ```
is_nan :: inline (x: $T) -> bool #modify {
    return float_parameter_valid("is_nan", T);
} {
    return x != x;
}

#scope_module

Impl :: #import "internal/numerics/math";

number_scalar :: (T: Type, what: string) -> bool, string {
    if !type_is_numeric(T) return false, tprint("Linear: % needs a number, not %", what, T);
    return true, "";
}

signed_number_scalar :: (T: Type, what: string) -> bool, string {
    if !type_is_numeric(T) return false, tprint("Linear: % needs a number, not %", what, T);

    if !type_is_signed(T) {
        return false, tprint("Linear: % needs a float or a signed integer, and % is unsigned: its value is already its distance from zero; convert it to a signed type if the sign matters", what, T);
    }

    return true, "";
}
