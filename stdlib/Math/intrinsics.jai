// Rounds up to a whole number.
//
// - x: the value to round.

// The smallest whole number not below `x`, as a `float` or `float64`. Infinities, NaN and values already whole are returned as they are.
//
// ```jai
// assert(ceil(1.2) == 2 && ceil(-1.8) == -1 && ceil(3.0) == 3);
// ```
// Sources: [@dinkelspiel/lavender, src/compositor/anim.jai:84], [@mimhufford/adventofcode, 2017/03.jai:7], [@qiekn/enigmash, src/core/camera.jai:52]
ceil :: (x: float64) -> float64 #intrinsic; @UseResult
// Rounds down to a whole number.
//
// - x: the value to round.

// The largest whole number not above `x`, as a `float` or `float64`. It rounds toward negative infinity, so `floor(-1.2)` is -2. Infinities, NaN and values already whole are returned as they are.
//
// ```jai
// assert(floor(1.8) == 1 && floor(-1.2) == -2 && floor(3.0) == 3);
// ```
// Sources: [@dinkelspiel/lavender, src/compositor/layout.jai:289], [@mimhufford/adventofcode, 2023/06.jai:42], [@jai-toolbox/math, module.jai:369]
floor :: (x: float64) -> float64 #intrinsic; @UseResult

// Rounds up to a whole number.
//
// - f: the value to round.

// The smallest whole number not below `x`, as a `float` or `float64`. Infinities, NaN and values already whole are returned as they are.
//
// ```jai
// assert(ceil(1.2) == 2 && ceil(-1.8) == -1 && ceil(3.0) == 3);
// ```
// Sources: [@dinkelspiel/lavender, src/compositor/anim.jai:84], [@mimhufford/adventofcode, 2017/03.jai:7], [@qiekn/enigmash, src/core/camera.jai:52]
ceil :: (f: float) -> float #intrinsic; @UseResult

// Rounds down to a whole number.
//
// - f: the value to round.

// The largest whole number not above `x`, as a `float` or `float64`. It rounds toward negative infinity, so `floor(-1.2)` is -2. Infinities, NaN and values already whole are returned as they are.
//
// ```jai
// assert(floor(1.8) == 1 && floor(-1.2) == -2 && floor(3.0) == 3);
// ```
// Sources: [@dinkelspiel/lavender, src/compositor/layout.jai:289], [@mimhufford/adventofcode, 2023/06.jai:42], [@jai-toolbox/math, module.jai:369]
floor :: (f: float) -> float #intrinsic; @UseResult

// Square root.
//
// - x: the value. Negative gives NaN.

// The square root of `x` as a `float` or `float64`, correctly rounded. A negative argument gives NaN; `sqrt(-0.0)` is -0.0 and `sqrt(infinity)` is infinity.
//
// ```jai
// assert(sqrt(9.0) == 3 && sqrt(cast(float64) 2) > 1.4142 && sqrt(0.0) == 0);
// assert(isnan(sqrt(-1.0)));
// ```
// Sources: [@dinkelspiel/lavender, src/compositor/anim.jai:83], [@mimhufford/adventofcode, 2017/03.jai:7], [@4iwen/raytracing, main.jai:17]
sqrt :: inline (x: float) -> float #intrinsic; @UseResult

// Square root.
//
// - x: the value. Negative gives NaN.

// The square root of `x` as a `float` or `float64`, correctly rounded. A negative argument gives NaN; `sqrt(-0.0)` is -0.0 and `sqrt(infinity)` is infinity.
//
// ```jai
// assert(sqrt(9.0) == 3 && sqrt(cast(float64) 2) > 1.4142 && sqrt(0.0) == 0);
// assert(isnan(sqrt(-1.0)));
// ```
// Sources: [@dinkelspiel/lavender, src/compositor/anim.jai:83], [@mimhufford/adventofcode, 2017/03.jai:7], [@4iwen/raytracing, main.jai:17]
sqrt :: (x: float64) -> float64 #intrinsic; @UseResult

// Sine.
//
// - x: the angle in radians.

// The sine of `x` in radians, as a `float` or `float64`. The result is in [-1, 1]; an infinite or NaN argument gives NaN. Accuracy for very large arguments is only as good as the platform's implementation.
//
// ```jai
// assert(sin(0.0) == 0);
// assert(abs(sin(PI / 2) - 1) < 0.00001);
// ```
// Sources: [@ninadsachania/snowflake-recursion, main.jai:26], [@ninadsachania/elementary-cellular-automaton, modules/raylib/reasings.jai:91], [@colinbellino/sokol-jai, examples/math.jai:57]
sin :: (x: float32) -> float32 #intrinsic; @UseResult

// Cosine.
//
// - x: the angle in radians.

// The cosine of `x` in radians, as a `float` or `float64`. The result is in [-1, 1]; an infinite or NaN argument gives NaN.
//
// ```jai
// assert(cos(0.0) == 1);
// assert(abs(cos(PI) + 1) < 0.00001);
// ```
// Sources: [@ninadsachania/snowflake-recursion, main.jai:26], [@ninadsachania/elementary-cellular-automaton, modules/raylib/reasings.jai:90], [@colinbellino/sokol-jai, examples/math.jai:58]
cos :: (x: float32) -> float32 #intrinsic; @UseResult

// Sine.
//
// - x: the angle in radians.

// The sine of `x` in radians, as a `float` or `float64`. The result is in [-1, 1]; an infinite or NaN argument gives NaN. Accuracy for very large arguments is only as good as the platform's implementation.
//
// ```jai
// assert(sin(0.0) == 0);
// assert(abs(sin(PI / 2) - 1) < 0.00001);
// ```
// Sources: [@ninadsachania/snowflake-recursion, main.jai:26], [@ninadsachania/elementary-cellular-automaton, modules/raylib/reasings.jai:91], [@colinbellino/sokol-jai, examples/math.jai:57]
sin :: (x: float64) -> float64 #intrinsic; @UseResult
// Cosine.
//
// - x: the angle in radians.

// The cosine of `x` in radians, as a `float` or `float64`. The result is in [-1, 1]; an infinite or NaN argument gives NaN.
//
// ```jai
// assert(cos(0.0) == 1);
// assert(abs(cos(PI) + 1) < 0.00001);
// ```
// Sources: [@ninadsachania/snowflake-recursion, main.jai:26], [@ninadsachania/elementary-cellular-automaton, modules/raylib/reasings.jai:90], [@colinbellino/sokol-jai, examples/math.jai:58]
cos :: (x: float64) -> float64 #intrinsic; @UseResult
