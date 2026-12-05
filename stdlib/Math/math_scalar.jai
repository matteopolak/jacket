#import "Basic";

// The circle constant 2*PI as a `float`: the `float` nearest 2*PI, which is twice `PI` (6.2831855).
//
// ```jai
// assert(abs(TAU - 2 * PI) < 0.0001);
// ```
// Sources: [@jblow-stream-2019-01-29-compiler-programming-reducing-dependencies, 1:31:54], [@colinbellino/sokol-jai, examples/math.jai:80], [@jai-toolbox/turns, module.jai:62]
TAU :: cast(float32) 6.28318530717958647692;
// The circle constant 2*PI at `float64` precision.
// Sources: [@jblow-stream-2019-01-29-compiler-programming-reducing-dependencies, 1:31:54], [@awayofmusic/awayofmusic, thegame_audio.jai:943], [@tackwin/iceescape, src/GUI2.jai:1566]
TAU64 :: 6.28318530717958648;
// Pi as a `float` (3.1415927). Use `PI64` for double precision.
//
// ```jai
// assert(abs(PI - 3.14159) < 0.0001);
// ```
// Sources: [@max3a3/sdl3_jacket_jai, src/sdl-examples/depth_array.jai:329], [@ninadsachania/elementary-cellular-automaton, modules/raylib/raymath.jai:8], [@ninadsachania/snowflake-recursion, main.jai:11]
PI :: cast(float32) 3.1415927;
// Pi as a `float64` (3.141592653589793).
// Sources: [@jblow-stream-2020-12-04-compiler-lets-do-math-functions-then, 1:15:27], [@jblow-stream-2019-01-29-compiler-programming-reducing-dependencies, 1:31:54], [@ctzcs/jailib, kit/world/camera3d.jai:44]
PI64 :: 3.141592653589793;
// The square root of 2 as an untyped floating constant (about 1.41421356).
// Sources: [@dmoa/fishgame, source/player.jai:59]
SQRT2 :: 1.41421356237309504880;
// One over the square root of 2 (about 0.70710678), the square root of one half.
// Sources: [@gabrielmfern/calculator, modules/forbear/module.jai:3386], [@gabrielmfern/forbear, forbear.jai:954]
SQRTH :: 0.70710678118654752440;
// The first of three pieces `DP1 + DP2 + DP3` that together hold pi/4 to more precision than a `float64`, so that a multiple of pi/4 can be subtracted from a large angle without losing its low bits (Cody-Waite argument reduction). Only useful when writing trigonometric functions.
// Sources: [@rainbowism/simple_framework, math/cephes.jai:230]
DP1 :: 7.85398125648498535156E-1;
// The second piece of pi/4 for argument reduction; see `DP1`.
// Sources: [@rainbowism/simple_framework, math/cephes.jai:230]
DP2 :: 3.77489470793079817668E-8;
// The third piece of pi/4 for argument reduction; see `DP1`.
// Sources: [@rainbowism/simple_framework, math/cephes.jai:230]
DP3 :: 2.69515142907905952645E-15;
// An angle magnitude of about 1.07e9 (2^30) beyond which a trigonometric function written with `DP1` to `DP3` reduction has lost every significant digit. `sin` and `cos` here do not consult it; it is kept for code that does.
// Sources: [@rainbowism/simple_framework, math/cephes.jai:173]
LOSSTH: float64 : 1.073741824e9;
// `1.000001`: how far outside [-1, 1] an `asin` or `acos` argument could be before older code reported an error. `asin` and `acos` here return NaN for any argument beyond +/-1 and do not use it.
ASIN_AND_ACOS_ERROR_REPORTING_LIMIT :: 1.000001;
// The largest finite half-precision value, 65504, as a `float`.
// Sources: [@qiekn/jai-software-rasterizer, 051_MVP.jai:71]
FLOAT16_MAX: float : 65504.0;
// The smallest positive normal `float`, about 1.1755e-38. It is not the most negative float: use `-FLOAT32_MAX` for that.
// Sources: [@tracemyers/ack, math/limits.jai:24], [@qiekn/jai-software-raytracer, src/utils.jai:78], [@loochio/jeng1, source/world.jai:323]
FLOAT32_MIN :: 0h00800000;
// The largest finite `float`, about 3.4028235e38.
// Sources: [@dinkelspiel/lavender, src/compositor/layout.jai:352], [@mimhufford/adventofcode, 2025/08.jai:8], [@jai-toolbox/math, axis_aligned_bounding_box.jai:24]
FLOAT32_MAX :: 0h7F7FFFFF;
// Positive infinity as a `float`. Negate it for negative infinity.
// Sources: [@irvingwash/pcompa, main.jai:30], [@qiekn/jai-software-raytracer, src/camera.jai:127], [@cbouwense/xcom-clone, utils.jai:51]
FLOAT32_INFINITY :: 0h7F800000;
// A quiet-or-signalling NaN (bit pattern `0x7FBFFFFF`) as a `float`. It compares unequal to every value including itself; test for it with `isnan`, not `==`.
// Sources: [@gabrielmfern/forbear, forbear.jai:21], [@shimusa/mathextensions, Types.jai:299], [@acoto87/jai-modules, math-jai/math.jai:56]
FLOAT32_NAN :: 0h7FBFFFFF;
// The smallest positive normal `float64`, about 2.2250738585072014e-308. It is not the most negative double: use `-FLOAT64_MAX`.
// Sources: [@tracemyers/ack, math/limits.jai:26], [@tracemyers/big-mango, modules/Red_Mango_Core/number_interpretation.jai:92], [@acoto87/jai-modules, math-jai/math.jai:59]
FLOAT64_MIN :: 0h00100000_00000000;
// The largest finite `float64`, about 1.7976931348623157e308.
// Sources: [@4iwen/voxerra, engine/math/noise.jai:41], [@shimusa/mathextensions, LAPACK/BLAS_Level1/_nrm2.jai:42], [@acoto87/jai-modules, math-jai/math.jai:60]
FLOAT64_MAX :: 0h7FEFFFFF_FFFFFFFF;
// Positive infinity as a `float64`.
// Sources: [@frading/jai-2-029-nan-handling, repro_full.jai:58], [@sjorsdonkers/toml-jai, src/parser.jai:164], [@shimusa/mathextensions, Vector.jai:851]
FLOAT64_INFINITY :: 0h7FF00000_00000000;
// A NaN (bit pattern `0x7FF7FFFFFFFFFFFF`) as a `float64`; test for it with `isnan`.
// Sources: [@sjorsdonkers/toml-jai, src/parser.jai:166], [@shimusa/mathextensions, Quaternion.jai:43], [@acoto87/jai-modules, math-jai/math.jai:62]
FLOAT64_NAN :: 0h7FF7FFFF_FFFFFFFF;
// The smallest `s8`, -128. The `S*_MIN`, `S*_MAX` and `U*_MAX` constants are typed, so they can be used where the matching integer type is expected without a cast.
// Sources: [@grouflon/yae-jai, imgui/imgui.jai:394], [@tracemyers/ack, math/limits.jai:16], [@acoto87/jai-modules, math-jai/math.jai:64]
S8_MIN: s8 : -128;
// The largest `s8`, 127.
// Sources: [@grouflon/yae-jai, imgui/imgui.jai:394], [@tracemyers/ack, math/limits.jai:47], [@acoto87/jai-modules, math-jai/math.jai:65]
S8_MAX: s8 : 127;
// The largest `u8`, 255.
// Sources: [@gmoshkin/dotfiles, jai/sandbox.jai:592], [@grouflon/clox, compiler.jai:23], [@acoto87/jai-modules, math-jai/math.jai:66]
U8_MAX: u8 : 255;
// The smallest `s16`, -32768.
// Sources: [@grouflon/yae-jai, imgui/imgui.jai:395], [@mimhufford/adventofcode, 2015/21.jai:9], [@tracemyers/ack, math/limits.jai:18]
S16_MIN: s16 : -32768;
// The largest `s16`, 32767.
// Sources: [@grouflon/yae-jai, imgui/imgui.jai:395], [@mimhufford/adventofcode, 2015/21.jai:8], [@tracemyers/ack, math/limits.jai:49]
S16_MAX: s16 : 32767;
// The largest `u16`, 65535.
// Sources: [@mimhufford/adventofcode, 2015/09.jai:21], [@gabrielmfern/forbear, forbear.jai:23], [@rytc/enet-jai, enet.jai:1710]
U16_MAX: u16 : 0xffff;
// The smallest `s32`, -2147483648.
// Sources: [@grouflon/yae-jai, imgui/imgui.jai:396], [@mimhufford/adventofcode, 2018/06.jai:6], [@isomorphic-tech/fuzzy-match-jai, Fuzzy_Match/fuzzy_match.jai:8]
S32_MIN: s32 : 0x8000_0000;
// The largest `s32`, 2147483647.
// Sources: [@mimhufford/adventofcode, 2018/06.jai:6], [@baileysostek/jaispritesheet, JaiSpritesheet/src/binary_packer.jai:20], [@lunatoid/rematch, modules/Rematch/compile.jai:634]
S32_MAX: s32 : 0x7fff_ffff;
// The largest `u32`, 4294967295.
// Sources: [@mimhufford/adventofcode, 2015/20.jai:27], [@jatinchowdhury18/clap-jai, src/id.jai:5], [@rytc/enet-jai, enet.jai:223]
U32_MAX: u32 : 0xffff_ffff;
// The smallest `s64`, -9223372036854775808.
// Sources: [@grouflon/yae-jai, imgui/imgui.jai:397], [@mimhufford/adventofcode, 2015/13.jai:57], [@stuart-mouse/jai-lsd, parse.jai:191]
S64_MIN: s64 : 0x8000_0000_0000_0000;
// The largest `s64`, 9223372036854775807.
// Sources: [@mimhufford/adventofcode, 2015/22.jai:12], [@superjustin5000/tools_jai, fbx.jai:332], [@isomorphic-tech/jai-sqlite, module.jai:319]
S64_MAX: s64 : 0x7fff_ffff_ffff_ffff;
// The largest `u64`, 18446744073709551615.
// Sources: [@grouflon/yae-jai, imgui/imgui.jai:412], [@mimhufford/adventofcode, 2015/24.jai:7], [@mcourteaux/jai-arithmetic-coding, module.jai:186]
U64_MAX: u64 : 0xffff_ffff_ffff_ffff;

// `sin(x)` when `IS_SIN` is true, `cos(x)` otherwise.
//
// - x: the angle in radians.
// - IS_SIN: picks sine or cosine at compile time.

// `sin(x)` when the compile-time flag `IS_SIN` is true, otherwise `cos(x)`, for `float64`. Lets generic code choose at compile time.
//
// ```jai
// assert(sin_or_cos(0.0, true) == 0 && sin_or_cos(0.0, false) == 1);
// ```
// Sources: [@jblow-stream-2020-12-04-compiler-lets-do-math-functions-then, 2:43:24], [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 0:39:20], [@awayofmusic/awayofmusic, thegame_audio.jai:1145]
sin_or_cos :: (x: float64, $IS_SIN: bool) -> float64 {
    #if IS_SIN return sin(x);
    else return cos(x);
}

// Limits the value behind `pointer` to `low..high`, in place.
//
// - pointer: the value to limit.
// - low: the smallest value allowed.
// - high: the largest value allowed.

// Limits the value `pointer` points to into [`low`, `high`], in place. Unlike a `clamp` that returns a value, this edits the variable. With `low > high` the value ends at `high`. A NaN is left as it is, because every comparison with it is false.
//
// ```jai
// x := 15;
// Clamp(*x, 0, 10);
// assert(x == 10);
// ```
// Sources: [@jblow-stream-2025-04-19-ball-passing, 0:50:28], [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:55:03], [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-rdtnbpnvatm, 0:01:04]
Clamp :: inline (pointer: *$T, low: T, high: T) {
    if pointer.* < low pointer.* = low;
    if pointer.* > high pointer.* = high;
}

// Absolute value. Asserts on the most negative number, which has no positive twin.
//
// - x: the value.

// The absolute value. For `s8`, `s16`, `s32` and `s64` it asserts on the most negative value, which has no positive counterpart. For `float` and `float64` it clears the sign bit, so `abs(-0.0)` is +0.0, `abs(-infinity)` is infinity and a NaN keeps its payload. Vectors take the absolute value of each component.
//
// ```jai
// assert(abs(-5) == 5 && abs(7) == 7);
// assert(abs(-2.5) == 2.5);
// assert(abs(xyz(-1, 2, -3)) == xyz(1, 2, 3));
// ```
// Sources: [@jblow-stream-2019-01-29-compiler-programming-reducing-dependencies, 1:31:42], [@dinkelspiel/lavender, src/compositor/anim.jai:26], [@mimhufford/adventofcode, 2017/03.jai:19]
abs :: inline (x: $T/ .[s64, s32, s16, s8]) -> T {
    if x >= 0 return x;
    assert(x != cast,trunc(T) ((cast(u64) 1) << (size_of(T) * 8 - 1)));
    return -x;
} @UseResult

// Absolute value.
//
// - x: the value.

// The absolute value. For `s8`, `s16`, `s32` and `s64` it asserts on the most negative value, which has no positive counterpart. For `float` and `float64` it clears the sign bit, so `abs(-0.0)` is +0.0, `abs(-infinity)` is infinity and a NaN keeps its payload. Vectors take the absolute value of each component.
//
// ```jai
// assert(abs(-5) == 5 && abs(7) == 7);
// assert(abs(-2.5) == 2.5);
// assert(abs(xyz(-1, 2, -3)) == xyz(1, 2, 3));
// ```
// Sources: [@jblow-stream-2019-01-29-compiler-programming-reducing-dependencies, 1:31:42], [@dinkelspiel/lavender, src/compositor/anim.jai:26], [@mimhufford/adventofcode, 2017/03.jai:19]
abs :: inline (x: float64) -> float64 {
    u: Bits64;
    u.f = x;
    u.u &= 0x7fff_ffff_ffff_ffff;
    return u.f;
} @UseResult

// Absolute value.
//
// - x: the value.

// The absolute value. For `s8`, `s16`, `s32` and `s64` it asserts on the most negative value, which has no positive counterpart. For `float` and `float64` it clears the sign bit, so `abs(-0.0)` is +0.0, `abs(-infinity)` is infinity and a NaN keeps its payload. Vectors take the absolute value of each component.
//
// ```jai
// assert(abs(-5) == 5 && abs(7) == 7);
// assert(abs(-2.5) == 2.5);
// assert(abs(xyz(-1, 2, -3)) == xyz(1, 2, 3));
// ```
// Sources: [@jblow-stream-2019-01-29-compiler-programming-reducing-dependencies, 1:31:42], [@dinkelspiel/lavender, src/compositor/anim.jai:26], [@mimhufford/adventofcode, 2017/03.jai:19]
abs :: inline (x: float32) -> float32 {
    u: Bits32;
    u.f = x;
    u.u &= 0x7fff_ffff;
    return u.f;
} @UseResult

// Whether `x` is NaN, and whether it is infinite (either sign).
//
// - x: the value to test.

// Returns two booleans for a `float` or `float64`: whether it is NaN, and whether it is an infinity of either sign.
//
// ```jai
// nan, inf := is_nan_is_inf(FLOAT32_INFINITY);
// assert(!nan && inf);
// nan, inf = is_nan_is_inf(FLOAT32_NAN);
// assert(nan && !inf);
// ```
// Sources: [@jblow-stream-2020-12-04-compiler-lets-do-math-functions-then, 2:05:29], [@frading/jai-2-029-nan-handling, repro_full.jai:77], [@sjorsdonkers/toml-jai, src/serialize.jai:273]
is_nan_is_inf :: (x: float64) -> (isnan: bool, isinf: bool) {
    return x != x, abs(x) == FLOAT64_INFINITY;
}

// Whether `x` is NaN, and whether it is infinite (either sign).
//
// - x: the value to test.

// Returns two booleans for a `float` or `float64`: whether it is NaN, and whether it is an infinity of either sign.
//
// ```jai
// nan, inf := is_nan_is_inf(FLOAT32_INFINITY);
// assert(!nan && inf);
// nan, inf = is_nan_is_inf(FLOAT32_NAN);
// assert(nan && !inf);
// ```
// Sources: [@jblow-stream-2020-12-04-compiler-lets-do-math-functions-then, 2:05:29], [@frading/jai-2-029-nan-handling, repro_full.jai:77], [@sjorsdonkers/toml-jai, src/serialize.jai:273]
is_nan_is_inf :: (x: float32) -> (isnan: bool, isinf: bool) {
    return x != x, abs(x) == FLOAT32_INFINITY;
}

// Whether `x` is NaN.
//
// - x: the value to test.

// True when `x` is NaN. This is the only reliable test, because NaN compares unequal to itself.
//
// ```jai
// assert(isnan(FLOAT32_NAN) && !isnan(1.0) && !isnan(FLOAT32_INFINITY));
// ```
// Sources: [@bsalmon842/bs_modules, mikktspace/module.jai:471], [@bhattaraiashish/pixl, modules/BxDF/tests.jai:372], [@acoto87/jai-modules, math-jai/math.jai:106]
isnan :: (x: float64) -> bool {
    return x != x;
}

// Whether `x` is NaN.
//
// - x: the value to test.

// True when `x` is NaN. This is the only reliable test, because NaN compares unequal to itself.
//
// ```jai
// assert(isnan(FLOAT32_NAN) && !isnan(1.0) && !isnan(FLOAT32_INFINITY));
// ```
// Sources: [@bsalmon842/bs_modules, mikktspace/module.jai:471], [@bhattaraiashish/pixl, modules/BxDF/tests.jai:372], [@acoto87/jai-modules, math-jai/math.jai:106]
isnan :: (x: float32) -> bool {
    return x != x;
}

// Whether `x` is infinite (either sign).
//
// - x: the value to test.

// True when `x` is positive or negative infinity. NaN is not infinite.
//
// ```jai
// assert(isinf(FLOAT32_INFINITY) && isinf(-FLOAT32_INFINITY));
// assert(!isinf(FLOAT32_MAX) && !isinf(FLOAT32_NAN));
// ```
// Sources: [@bsalmon842/bs_modules, mikktspace/module.jai:471], [@bhattaraiashish/pixl, modules/BxDF/tests.jai:373], [@acoto87/jai-modules, math-jai/math.jai:107]
isinf :: (x: float64) -> bool {
    return abs(x) == FLOAT64_INFINITY;
}

// Whether `x` is infinite (either sign).
//
// - x: the value to test.

// True when `x` is positive or negative infinity. NaN is not infinite.
//
// ```jai
// assert(isinf(FLOAT32_INFINITY) && isinf(-FLOAT32_INFINITY));
// assert(!isinf(FLOAT32_MAX) && !isinf(FLOAT32_NAN));
// ```
// Sources: [@bsalmon842/bs_modules, mikktspace/module.jai:471], [@bhattaraiashish/pixl, modules/BxDF/tests.jai:373], [@acoto87/jai-modules, math-jai/math.jai:107]
isinf :: (x: float32) -> bool {
    return abs(x) == FLOAT32_INFINITY;
}

// Whether `x` is neither NaN nor infinite.
//
// - x: the value to test.

// True when `x` is neither NaN nor infinite.
//
// ```jai
// assert(is_finite(1.0) && is_finite(FLOAT32_MAX));
// assert(!is_finite(FLOAT32_INFINITY) && !is_finite(FLOAT32_NAN));
// ```
// Sources: [@frading/jai-2-029-nan-handling, repro_full.jai:61], [@jai-toolbox/math, module.jai:345], [@tackwin/iceescape, src/GUI2.jai:2464]
is_finite :: (x: float64) -> bool {
    return !isnan(x) && !isinf(x);
}

// Whether `x` is neither NaN nor infinite.
//
// - x: the value to test.

// True when `x` is neither NaN nor infinite.
//
// ```jai
// assert(is_finite(1.0) && is_finite(FLOAT32_MAX));
// assert(!is_finite(FLOAT32_INFINITY) && !is_finite(FLOAT32_NAN));
// ```
// Sources: [@frading/jai-2-029-nan-handling, repro_full.jai:61], [@jai-toolbox/math, module.jai:345], [@tackwin/iceescape, src/GUI2.jai:2464]
is_finite :: (x: float) -> bool {
    return !isnan(x) && !isinf(x);
}

// The part of `x` above its floor, in `0..1`. Negative values wrap up, so -0.25 gives 0.75.
//
// - x: the value.

// The fractional part `x - floor(x)`, always in [0, 1) for finite `x`. For a negative `x` this is not the part after the decimal point: `frac(-1.25)` is 0.75. Only `float` and `float64`.
//
// ```jai
// assert(frac(2.25) == 0.25 && frac(-1.25) == 0.75 && frac(3.0) == 0);
// ```
// Sources: [@awayofmusic/awayofmusic, thegame_shared_library.jai:6802], [@tackwin/iceescape, src/game_loop.jai:1463], [@alecgoncharow/tinyrenderer-jai, src/draw.jai:88]
frac :: inline (x: $T) -> T #modify {
    return T == float32 || T == float64;
} {
    return x - floor(x);
}

// Remainder of `x / y` that takes the sign of `y`, so the result cycles through `0..y`. A zero
// divisor prints a message and returns infinity.
//
// - x: the dividend.
// - y: the divisor.

// `x` wrapped into [0, `divisor`) as `x - floor(x / divisor) * divisor`: the result has the sign of `divisor`, so a negative `x` cycles around instead of going negative (unlike the C `fmod`). A zero divisor prints a message to standard error and returns infinity.
//
// ```jai
// assert(fmod_cycling(7.0, 3.0) == 1);
// assert(fmod_cycling(-1.0, 3.0) == 2);
// assert(fmod_cycling(5.5, 2.0) == 1.5);
// ```
// Sources: [@thegag96/raspberry-jai, src/main.jai:130], [@baileysostek/jaispritesheet, JaiSpritesheet/example/src/game.jai:123], [@ali5937/bunny_mark_simp, main.jai:127]
fmod_cycling :: inline (x: float64, y: float64) -> float64 {
    if y == 0 {
        print("fmod_cycling: zero divisor\n", to_standard_error = true);
        return FLOAT64_INFINITY;
    }

    return x - floor(x / y) * y;
}

// Remainder of `x / divisor` that takes the sign of `divisor`, so the result cycles through
// `0..divisor`.
//
// - x: the dividend.
// - divisor: the divisor. Zero prints a message and returns infinity.

// `x` wrapped into [0, `divisor`) as `x - floor(x / divisor) * divisor`: the result has the sign of `divisor`, so a negative `x` cycles around instead of going negative (unlike the C `fmod`). A zero divisor prints a message to standard error and returns infinity.
//
// ```jai
// assert(fmod_cycling(7.0, 3.0) == 1);
// assert(fmod_cycling(-1.0, 3.0) == 2);
// assert(fmod_cycling(5.5, 2.0) == 1.5);
// ```
// Sources: [@thegag96/raspberry-jai, src/main.jai:130], [@baileysostek/jaispritesheet, JaiSpritesheet/example/src/game.jai:123], [@ali5937/bunny_mark_simp, main.jai:127]
fmod_cycling :: inline (x: float, divisor: float) -> float {
    return cast(float) fmod_cycling(cast(float64) x, cast(float64) divisor);
}

// Limits `f` to `0..1`.
//
// - f: the value.

// Clamps to [0, 1]: `float`, `float64`, and each component of a vector. A NaN is returned as it is.
//
// ```jai
// assert(saturate(1.5) == 1 && saturate(-0.5) == 0 && saturate(0.25) == 0.25);
// assert(saturate(xyz(2, -1, 0.5)) == xyz(1, 0, 0.5));
// ```
// Sources: [@murky15/codebase, code/archive/bean_game/main.jai:270], [@jdiaz97/bombjai, src/gfx/lighting.jai:271], [@bhattaraiashish/pixl, source/scene.jai:297]
saturate :: (f: float) -> float {
    return clamp(f, 0.0, 1.0);
}

// Limits `f` to `0..1`.
//
// - f: the value.

// Clamps to [0, 1]: `float`, `float64`, and each component of a vector. A NaN is returned as it is.
//
// ```jai
// assert(saturate(1.5) == 1 && saturate(-0.5) == 0 && saturate(0.25) == 0.25);
// assert(saturate(xyz(2, -1, 0.5)) == xyz(1, 0, 0.5));
// ```
// Sources: [@murky15/codebase, code/archive/bean_game/main.jai:270], [@jdiaz97/bombjai, src/gfx/lighting.jai:271], [@bhattaraiashish/pixl, source/scene.jai:297]
saturate :: (f: float64) -> float64 {
    return clamp(f, 0.0, 1.0);
}

// `a` times itself.
//
// - a: the value.

// `a * a`, for any type with `*`.
//
// ```jai
// assert(square(3) == 9 && square(1.5) == 2.25);
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:22], [@murky15/codebase, code/archive/bean_game/main.jai:206], [@superjustin5000/tools_jai, mathh.jai:27]
square :: (a: $T) -> T {
    return a * a;
}

// Rounds `x` down to a multiple of 1/16.
//
// - x: the value.

// Rounds `x` down to a multiple of 1/16: `floor(16 * x) / 16`. Only `float64`.
//
// ```jai
// assert(reduc(cast(float64) 1.99) == 1.9375 && reduc(cast(float64) -0.01) == -0.0625);
// ```
reduc :: (x: float64) -> float64 {
    return floor(16 * x) / 16;
}

// Linear blend from `a` to `b`. Not clamped, so `t` outside `0..1` extrapolates.
//
// - a: the result at `t` = 0.
// - b: the result at `t` = 1.
// - t: how far from `a` towards `b`.

// The linear interpolation `a + (b - a) * t`: `a` at `t = 0`, `b` at `t = 1`. `t` is not clamped, so values outside [0, 1] extrapolate. Works on `float`, `float64`, vectors, `Matrix3` (element by element) and quaternions (a plain component interpolation that is not normalized; see `nlerp` and `slerp`).
//
// ```jai
// assert(lerp(10.0, 20.0, 0.25) == 12.5);
// assert(lerp(10.0, 20.0, 2.0) == 30);
// assert(lerp(xyz(0, 0, 0), xyz(2, 4, 6), 0.5) == xyz(1, 2, 3));
// ```
// Sources: [@4iwen/raytracing, main.jai:32], [@jai-toolbox/math, module.jai:28], [@arjenwitteveen/jai-midi, examples/keys.jai:166]
lerp :: inline (a: float, b: float, t: float) -> float {
    return a + (b - a) * t;
} @UseResult

// Linear blend from `a` to `b`. Not clamped, so `t` outside `0..1` extrapolates.
//
// - a: the result at `t` = 0.
// - b: the result at `t` = 1.
// - t: how far from `a` towards `b`.

// The linear interpolation `a + (b - a) * t`: `a` at `t = 0`, `b` at `t = 1`. `t` is not clamped, so values outside [0, 1] extrapolate. Works on `float`, `float64`, vectors, `Matrix3` (element by element) and quaternions (a plain component interpolation that is not normalized; see `nlerp` and `slerp`).
//
// ```jai
// assert(lerp(10.0, 20.0, 0.25) == 12.5);
// assert(lerp(10.0, 20.0, 2.0) == 30);
// assert(lerp(xyz(0, 0, 0), xyz(2, 4, 6), 0.5) == xyz(1, 2, 3));
// ```
// Sources: [@4iwen/raytracing, main.jai:32], [@jai-toolbox/math, module.jai:28], [@arjenwitteveen/jai-midi, examples/keys.jai:166]
lerp :: inline (a: float64, b: float64, t: float64) -> float64 {
    return a + (b - a) * t;
} @UseResult

// Linear blend from `a` to `b` for any type that supports `+`, `-` and `*` by a float.
//
// - a: the result at `t` = 0.
// - b: the result at `t` = 1.
// - t: how far from `a` towards `b`.

// The linear interpolation `a + (b - a) * t`: `a` at `t = 0`, `b` at `t = 1`. `t` is not clamped, so values outside [0, 1] extrapolate. Works on `float`, `float64`, vectors, `Matrix3` (element by element) and quaternions (a plain component interpolation that is not normalized; see `nlerp` and `slerp`).
//
// ```jai
// assert(lerp(10.0, 20.0, 0.25) == 12.5);
// assert(lerp(10.0, 20.0, 2.0) == 30);
// assert(lerp(xyz(0, 0, 0), xyz(2, 4, 6), 0.5) == xyz(1, 2, 3));
// ```
// Sources: [@4iwen/raytracing, main.jai:32], [@jai-toolbox/math, module.jai:28], [@arjenwitteveen/jai-midi, examples/keys.jai:166]
lerp :: (a: $R, b: R, t: float) -> R #modify {
    return R != float32 && R != float64;
} {
    return a + (b - a) * t;
} @UseResult

// The sign bit of `x`: 1 for negative numbers (and -0), 0 otherwise.
//
// - x: the value.

// 1 when the sign bit of `x` is set and 0 otherwise, as a `u64`. Unlike `x < 0` it tells `-0.0` from `0.0` and sees the sign of a NaN. Only `float64`.
//
// ```jai
// assert(signbit(cast(float64) -1) == 1 && signbit(cast(float64) 1) == 0);
// assert(signbit(cast(float64) -0.0) == 1);
// ```
// Sources: [@jblow-stream-2020-12-04-compiler-lets-do-math-functions-then, 1:15:10], [@murky15/codebase, code/archive/bean_game/common.jai:340]
signbit :: inline (x: float64) -> u64 {
    u: Bits64;
    u.f = x;
    return u.u >> 63;
}

// Splits `x` into a fraction in `0.5..1` (same sign) and a power of two, so `x` is `result *
// 2^pow2`. Zero, infinity and NaN come back unchanged with a power of 0.
//
// - x: the value to split.

// Splits a `float64` into a fraction and a power of two, `x = fraction * 2^exponent` with `abs(fraction)` in [0.5, 1). Zero, infinities and NaN come back unchanged with exponent 0. Subnormals are handled.
//
// ```jai
// m, e := frexp(cast(float64) 8);
// assert(m == 0.5 && e == 4);
// m, e = frexp(cast(float64) -0.75);
// assert(m == -0.75 && e == 0);
// ```
// Sources: [@gorevojd/my-jai-math, scalar_math.jai:6]
frexp :: (x: float64) -> (result: float64, pow2: s32) {
    if x == 0 || !is_finite(x) return x, 0;

    u: Bits64;
    u.f = x;
    e := cast(s32) ((u.u >> 52) & 0x7ff);
    adjust: s32 = 0;

    if e == 0 {
        u.f = x * 18014398509481984.0;
        e = cast(s32) ((u.u >> 52) & 0x7ff);
        adjust = -54;
    }

    u.u = (u.u & 0x800f_ffff_ffff_ffff) | 0x3fe0_0000_0000_0000;

    return u.f, e - 1022 + adjust;
}

// `x * 2^pw2`.
//
// - x: the value to scale.
// - pw2: the power of two to scale by.

// `x * 2^pw2`, computed exactly by exponent arithmetic (the inverse of `frexp`). An exponent beyond the range gives infinity or zero (with the sign of `x`), and the final underflow rounds once. Zero, infinities and NaN are returned unchanged. Only `float64`.
//
// ```jai
// assert(ldexp(cast(float64) 0.5, 4) == 8);
// assert(ldexp(cast(float64) 3, -1) == 1.5);
// assert(isinf(ldexp(cast(float64) 1, 2000)));
// ```
// Sources: [@gorevojd/my-jai-math, scalar_math.jai:6]
ldexp :: (x: float64, pw2: s32) -> float64 {
    if x == 0 || !is_finite(x) return x;

    n := pw2;
    r := x;

    // Chunking keeps the final underflow rounding in one multiplication.
    while n > 1023 {
        r *= 8.98846567431158e307;
        n -= 1023;
        if isinf(r) return r;
    }

    while n < -1022 {
        r *= 2.2250738585072014e-308;
        n += 1022;
        if r == 0 return r;
    }

    u: Bits64;
    u.u = (cast(u64) (n + 1023)) << 52;

    return r * u.f;
}

// Natural logarithm. Negative or NaN gives NaN, zero gives negative infinity.
//
// - x: the value.

// The natural logarithm. `log(0)` is negative infinity, a negative or NaN argument gives NaN, and `log(infinity)` is infinity. `float` and `float64`; the `float` form computes in `float64` and rounds. Written in Jai, so the last digit can differ from a C library's `log`.
//
// ```jai
// assert(abs(log(cast(float64) 1)) < 0.0000001);
// assert(abs(log(cast(float64) 2.718281828459045) - 1) < 0.0000001);
// assert(log(cast(float64) 0) == -FLOAT64_INFINITY && isnan(log(cast(float64) -1)));
// ```
// Sources: [@ahmedqarmout2/raylib-jai, examples/audio/audio_spectrum_visualizer.jai:247], [@jai-toolbox/math, module.jai:52], [@historybeginsatsumer/jai-numerics, numerics/stats/random.jai:30]
log :: (x: float64) -> float64 {
    if isnan(x) || x < 0 return FLOAT64_NAN;
    if x == 0 return -FLOAT64_INFINITY;
    if isinf(x) return x;

    m, e := frexp(x);
    if m < SQRTH {
        m *= 2;
        e -= 1;
    }

    z := (m - 1) / (m + 1);
    z2 := z * z;
    term := z;
    total := z;

    for k: 1..24 {
        term *= z2;
        total += term / cast(float64) (2 * k + 1);
    }

    return 2 * total + cast(float64) e * 0.693147180559945309417;
}

// Natural logarithm. Negative or NaN gives NaN, zero gives negative infinity.
//
// - x: the value.

// The natural logarithm. `log(0)` is negative infinity, a negative or NaN argument gives NaN, and `log(infinity)` is infinity. `float` and `float64`; the `float` form computes in `float64` and rounds. Written in Jai, so the last digit can differ from a C library's `log`.
//
// ```jai
// assert(abs(log(cast(float64) 1)) < 0.0000001);
// assert(abs(log(cast(float64) 2.718281828459045) - 1) < 0.0000001);
// assert(log(cast(float64) 0) == -FLOAT64_INFINITY && isnan(log(cast(float64) -1)));
// ```
// Sources: [@ahmedqarmout2/raylib-jai, examples/audio/audio_spectrum_visualizer.jai:247], [@jai-toolbox/math, module.jai:52], [@historybeginsatsumer/jai-numerics, numerics/stats/random.jai:30]
log :: inline (x: float) -> float {
    return cast(float) log(cast(float64) x);
}

// `e` raised to `x`. Overflow gives infinity, underflow gives 0.
//
// - x: the exponent.

// `e` raised to `x`. Overflow gives infinity (above about 709.78 for `float64`), underflow gives zero, NaN stays NaN. `float` and `float64`; the `float` form computes in `float64` and rounds. Written in Jai, so the last digit can differ from a C library's `exp`.
//
// ```jai
// assert(exp(cast(float64) 0) == 1);
// assert(abs(exp(cast(float64) 1) - 2.718281828459045) < 0.000001);
// assert(isinf(exp(cast(float64) 1000)) && exp(cast(float64) -1000) == 0);
// ```
// Sources: [@ahmedqarmout2/raylib-jai, examples/core/core_2d_camera_mouse_zoom.jai:60], [@jai-toolbox/math, module.jai:36], [@tackwin/ground, Algebra.jai:72]
exp :: (x: float64) -> float64 {
    if isnan(x) return x;
    if x > 709.782712893384 return FLOAT64_INFINITY;
    if x < -745.133219101941 return 0;

    n := cast(s32) floor(x * 1.44269504088896340736 + 0.5);
    r := (x - cast(float64) n * 0.6931471803691238) - cast(float64) n * 1.9082149292705877e-10;
    term: float64 = 1;
    total: float64 = 1;

    for k: 1..20 {
        term *= r / cast(float64) k;
        total += term;
    }

    return ldexp(total, n);
}

// `e` raised to `x`. Overflow gives infinity, underflow gives 0.
//
// - x: the exponent.

// `e` raised to `x`. Overflow gives infinity (above about 709.78 for `float64`), underflow gives zero, NaN stays NaN. `float` and `float64`; the `float` form computes in `float64` and rounds. Written in Jai, so the last digit can differ from a C library's `exp`.
//
// ```jai
// assert(exp(cast(float64) 0) == 1);
// assert(abs(exp(cast(float64) 1) - 2.718281828459045) < 0.000001);
// assert(isinf(exp(cast(float64) 1000)) && exp(cast(float64) -1000) == 0);
// ```
// Sources: [@ahmedqarmout2/raylib-jai, examples/core/core_2d_camera_mouse_zoom.jai:60], [@jai-toolbox/math, module.jai:36], [@tackwin/ground, Algebra.jai:72]
exp :: inline (x: float) -> float {
    return cast(float) exp(cast(float64) x);
}

// `x` raised to the power `y`.
//
// - x: the base.
// - y: the exponent.

// `x` raised to `y`, for `float` and `float64` (the `float` form computes in `float64` and rounds). Whole exponents below 2^31 use repeated multiplication, so `pow(x, 2)` is exactly `x * x`. Edge cases: `y == 0` or `x == 1` gives 1 even for NaN; any other NaN gives NaN; a negative `x` with a non-whole `y` gives NaN; a zero `x` with negative `y` gives infinity.
//
// ```jai
// assert(pow(cast(float64) 2, 10) == 1024);
// assert(pow(cast(float64) 2, -2) == 0.25);
// assert(pow(cast(float64) -2, 3) == -8);
// assert(isnan(pow(cast(float64) -8, 0.5)));
// assert(pow(FLOAT64_NAN, 0) == 1);
// ```
// Sources: [@mimhufford/adventofcode, 2021/23.jai:85], [@asu4net/stb_image_jai, modules/stb_image_jai/module.jai:331], [@jai-toolbox/math, module.jai:54]
pow :: (x: float64, y: float64) -> float64 {
    if y == 0 || x == 1 return 1;
    if isnan(x) || isnan(y) return FLOAT64_NAN;

    if isinf(y) {
        a := abs(x);
        if a == 1 return 1;
        if (a > 1) == (y > 0) return FLOAT64_INFINITY;
        return 0;
    }

    // jailint: allow(float_equality): testing for a whole number
    if floor(y) == y && abs(y) < 2147483648.0 {
        n := cast(u32) abs(y);
        base := x;

        if y < 0 base = 1 / x;

        result: float64 = 1;

        while n > 0 {
            if (n & 1) != 0 result *= base;
            n >>= 1;
            if n > 0 base *= base;
        }

        return result;
    }

    neg := signbit(x) != 0;
    odd := false;

    if neg {
        // jailint: allow(float_equality): testing for a whole number
        if floor(y) != y && x != 0 && !isinf(x) return FLOAT64_NAN;
        odd = abs(y) < 9007199254740992.0 && fmod_cycling(abs(y), 2.0) == 1;
    }

    r: float64;

    if x == 0 {
        if y > 0 r = 0;
        else r = FLOAT64_INFINITY;
    } else r = exp(y * log(abs(x)));

    if odd return -r;

    return r;
}

// `x` raised to `power`.
//
// - x: the base.
// - power: the exponent.

// `x` raised to `y`, for `float` and `float64` (the `float` form computes in `float64` and rounds). Whole exponents below 2^31 use repeated multiplication, so `pow(x, 2)` is exactly `x * x`. Edge cases: `y == 0` or `x == 1` gives 1 even for NaN; any other NaN gives NaN; a negative `x` with a non-whole `y` gives NaN; a zero `x` with negative `y` gives infinity.
//
// ```jai
// assert(pow(cast(float64) 2, 10) == 1024);
// assert(pow(cast(float64) 2, -2) == 0.25);
// assert(pow(cast(float64) -2, 3) == -8);
// assert(isnan(pow(cast(float64) -8, 0.5)));
// assert(pow(FLOAT64_NAN, 0) == 1);
// ```
// Sources: [@mimhufford/adventofcode, 2021/23.jai:85], [@asu4net/stb_image_jai, modules/stb_image_jai/module.jai:331], [@jai-toolbox/math, module.jai:54]
pow :: inline (x: float, power: float) -> float {
    return cast(float) pow(cast(float64) x, cast(float64) power);
}

// Arctangent, in radians between -pi/2 and pi/2.
//
// - x: the value.

// The arc tangent of `x` in radians, in (-pi/2, pi/2). `float` and `float64`. NaN and zero are returned as they are.
//
// ```jai
// assert(atan(cast(float64) 0) == 0);
// assert(abs(atan(cast(float64) 1) - PI64 / 4) < 0.000001);
// ```
// Sources: [@grouflon/yae-jai, editor/curve_editor.jai:335], [@tracemyers/ack, camera.jai:86], [@kujukuju/jaimath, module.jai:5067]
atan :: inline (x: float64) -> float64 {
    if isnan(x) || x == 0 return x;

    a := abs(x);
    base: float64 = 0;
    flip := a > 1;

    if flip a = 1 / a;

    if a > 0.414213562373095 {
        a = (a - 1) / (a + 1);
        base = PI64 / 4;
    }

    term := a;
    total := a;
    aa := -a * a;

    for k: 1..28 {
        term *= aa;
        total += term / cast(float64) (2 * k + 1);
    }

    total += base;
    if flip total = PI64 / 2 - total;
    if x < 0 return -total;

    return total;
}

// Arctangent, in radians between -pi/2 and pi/2.
//
// - y: the value.

// The arc tangent of `x` in radians, in (-pi/2, pi/2). `float` and `float64`. NaN and zero are returned as they are.
//
// ```jai
// assert(atan(cast(float64) 0) == 0);
// assert(abs(atan(cast(float64) 1) - PI64 / 4) < 0.000001);
// ```
// Sources: [@grouflon/yae-jai, editor/curve_editor.jai:335], [@tracemyers/ack, camera.jai:86], [@kujukuju/jaimath, module.jai:5067]
atan :: inline (y: float32) -> float32 {
    return cast(float) atan(cast(float64) y);
}

// Angle in radians of the point (`x`, `y`) from the positive x axis, between -pi and pi. Uses
// the signs of both to pick the quadrant.
//
// - y: the vertical component.
// - x: the horizontal component.

// The angle of the point (`x`, `y`) from the positive x axis in radians, in [-pi, pi], using the signs of both to pick the quadrant. Note the argument order: `y` first. `atan2(0, x)` is 0 for positive `x` and pi for negative `x` (negative pi when `y` is -0.0); `atan2(0, 0)` is 0. NaN in either argument gives NaN.
//
// ```jai
// assert(abs(atan2(cast(float64) 1, cast(float64) 1) - PI64 / 4) < 0.000001);
// assert(abs(atan2(cast(float64) 1, cast(float64) -1) - 3 * PI64 / 4) < 0.000001);
// assert(abs(atan2(cast(float64) -1, cast(float64) 0) + PI64 / 2) < 0.000001);
// ```
// Sources: [@jblow-stream-2021-07-04-aggro-situation, 1:23:17], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:25:25], [@ahmedqarmout2/raylib-jai, examples/shapes/shapes_ellipse_collision.jai:105]
atan2 :: (y: float64, x: float64) -> float64 {
    if isnan(x) || isnan(y) return FLOAT64_NAN;

    if y == 0 {
        if signbit(x) != 0 {
            if signbit(y) != 0 return -PI64;
            return PI64;
        }

        return y;
    }

    if x == 0 {
        if y < 0 return -PI64 / 2;
        return PI64 / 2;
    }

    if isinf(x) && isinf(y) {
        a := PI64 / 4;
        if x < 0 a = 3 * a;
        if y < 0 a = -a;
        return a;
    }

    a := atan(y / x);

    if x < 0 {
        if y < 0 a -= PI64;
        else a += PI64;
    }

    return a;
}

// Angle in radians of the point (`x`, `y`) from the positive x axis, between -pi and pi. Uses
// the signs of both to pick the quadrant.
//
// - y: the vertical component.
// - x: the horizontal component.

// The angle of the point (`x`, `y`) from the positive x axis in radians, in [-pi, pi], using the signs of both to pick the quadrant. Note the argument order: `y` first. `atan2(0, x)` is 0 for positive `x` and pi for negative `x` (negative pi when `y` is -0.0); `atan2(0, 0)` is 0. NaN in either argument gives NaN.
//
// ```jai
// assert(abs(atan2(cast(float64) 1, cast(float64) 1) - PI64 / 4) < 0.000001);
// assert(abs(atan2(cast(float64) 1, cast(float64) -1) - 3 * PI64 / 4) < 0.000001);
// assert(abs(atan2(cast(float64) -1, cast(float64) 0) + PI64 / 2) < 0.000001);
// ```
// Sources: [@jblow-stream-2021-07-04-aggro-situation, 1:23:17], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:25:25], [@ahmedqarmout2/raylib-jai, examples/shapes/shapes_ellipse_collision.jai:105]
atan2 :: (y: float, x: float) -> float {
    return cast(float) atan2(cast(float64) y, cast(float64) x);
}

// Arcsine, in radians between -pi/2 and pi/2.
//
// - x: the value. Outside `-1..1` gives NaN.

// The arc sine in radians, in [-pi/2, pi/2]. `float` and `float64`. An argument outside [-1, 1] gives NaN.
//
// ```jai
// assert(abs(asin(cast(float64) 1) - PI64 / 2) < 0.000001);
// assert(isnan(asin(cast(float64) 1.5)));
// ```
// Sources: [@irvingwash/metal, source/camera.jai:46], [@irvingwash/mechjet, src/fly_camera.jai:29], [@4iwen/voxerra, engine/math/transform.jai:57]
asin :: (x: float64) -> float64 {
    if abs(x) > 1 return FLOAT64_NAN;
    return atan2(x, sqrt((1 - x) * (1 + x)));
}

// Arccosine, in radians between 0 and pi.
//
// - x: the value. Outside `-1..1` gives NaN.

// The arc cosine in radians, in [0, pi]. `float` and `float64`. An argument outside [-1, 1] gives NaN.
//
// ```jai
// assert(acos(cast(float64) 1) == 0);
// assert(abs(acos(cast(float64) -1) - PI64) < 0.000001);
// assert(isnan(acos(cast(float64) 2)));
// ```
// Sources: [@grouflon/yae-jai, math/math.jai:122], [@jai-toolbox/math, module.jai:563], [@tackwin/ground, Algebra.jai:397]
acos :: (x: float64) -> float64 {
    if abs(x) > 1 return FLOAT64_NAN;
    return atan2(sqrt((1 - x) * (1 + x)), x);
}

// Arcsine, in radians between -pi/2 and pi/2.
//
// - theta: the value. Outside `-1..1` gives NaN.

// The arc sine in radians, in [-pi/2, pi/2]. `float` and `float64`. An argument outside [-1, 1] gives NaN.
//
// ```jai
// assert(abs(asin(cast(float64) 1) - PI64 / 2) < 0.000001);
// assert(isnan(asin(cast(float64) 1.5)));
// ```
// Sources: [@irvingwash/metal, source/camera.jai:46], [@irvingwash/mechjet, src/fly_camera.jai:29], [@4iwen/voxerra, engine/math/transform.jai:57]
asin :: inline (theta: float) -> float {
    return cast(float) asin(cast(float64) theta);
}

// Arccosine, in radians between 0 and pi.
//
// - theta: the value. Outside `-1..1` gives NaN.

// The arc cosine in radians, in [0, pi]. `float` and `float64`. An argument outside [-1, 1] gives NaN.
//
// ```jai
// assert(acos(cast(float64) 1) == 0);
// assert(abs(acos(cast(float64) -1) - PI64) < 0.000001);
// assert(isnan(acos(cast(float64) 2)));
// ```
// Sources: [@grouflon/yae-jai, math/math.jai:122], [@jai-toolbox/math, module.jai:563], [@tackwin/ground, Algebra.jai:397]
acos :: inline (theta: float) -> float {
    return cast(float) acos(cast(float64) theta);
}

// Tangent.
//
// - x: the angle in radians.

// The tangent of `x` in radians, computed as `sin(x) / cos(x)`, so it is huge but finite near odd multiples of pi/2 and gives NaN for an infinite argument. `float` and `float64`.
//
// ```jai
// assert(tan(0.0) == 0);
// assert(abs(tan(PI / 4) - 1) < 0.0001);
// ```
// Sources: [@max3a3/sdl3_jacket_jai, src/sdl-examples/example_common.jai:443], [@colinbellino/sokol-jai, examples/math.jai:7], [@jai-toolbox/turns, module.jai:69]
tan :: (x: float64) -> float64 {
    return sin(x) / cos(x);
} @UseResult

// Tangent.
//
// - theta: the angle in radians.

// The tangent of `x` in radians, computed as `sin(x) / cos(x)`, so it is huge but finite near odd multiples of pi/2 and gives NaN for an infinite argument. `float` and `float64`.
//
// ```jai
// assert(tan(0.0) == 0);
// assert(abs(tan(PI / 4) - 1) < 0.0001);
// ```
// Sources: [@max3a3/sdl3_jacket_jai, src/sdl-examples/example_common.jai:443], [@colinbellino/sokol-jai, examples/math.jai:7], [@jai-toolbox/turns, module.jai:69]
tan :: inline (theta: float) -> float {
    return sin(theta) / cos(theta);
} @UseResult

// Cotangent, `cos(x) / sin(x)`.
//
// - x: the angle in radians.

// The cotangent `cos(x) / sin(x)` for `float64`. At a multiple of pi the sine is (nearly) zero, so the result is huge or infinite.
//
// ```jai
// assert(abs(cot(PI64 / 4) - 1) < 0.000001);
// ```
// Sources: [@gorevojd/my-jai-math, scalar_math.jai:6], [@petengine/petengine, source/common/math/common.jai:348], [@nemoinfo/tensor, .old/tree.jai:258]
cot :: (x: float64) -> float64 {
    return cos(x) / sin(x);
}

// Converts a 16-bit half-precision float (given as its raw bits) to a `float`.
//
// - h: the bits of the half float.

// Converts the 16 bits of an IEEE half-precision float to a `float`, exactly (subnormals, infinities and NaN included). The `Float16` module wraps this with typed halves and the opposite direction.
//
// ```jai
// assert(half_to_float(0x3c00) == 1.0);
// assert(half_to_float(0xc000) == -2.0);
// assert(half_to_float(0x7bff) == 65504.0);
// ```
half_to_float :: (h: u16) -> float {
    sign := (cast(u32) (h & 0x8000)) << 16;
    e := cast(u32) ((h >> 10) & 31);
    m := cast(u32) (h & 1023);
    u: Bits32;

    if e == 0 {
        if m == 0 {
            u.u = sign;
            return u.f;
        }

        // 2^-24 is exactly representable in float32; this is intentional
        // binary32 arithmetic for a half subnormal's integer significand.
        f := cast(float) m * cast(float) 5.9604644775390625e-8;
        if sign != 0 return -f;

        return f;
    }

    if e == 31 u.u = sign | 0x7f800000 | (m << 13);
    else u.u = sign | ((e + 112) << 23) | (m << 13);

    return u.f;
}

#scope_file
Bits32 :: union {
    f: float32;
    u: u32;
}

Bits64 :: union {
    f: float64;
    u: u64;
}
