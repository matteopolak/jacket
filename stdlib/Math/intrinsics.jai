// Rounds up to a whole number.
//
// - x: the value to round.

// The smallest whole number not below `x`, as a `float` or `float64`. Infinities, NaN and values already whole are returned as they are.
//
// ```jai
// assert(ceil(1.2) == 2 && ceil(-1.8) == -1 && ceil(3.0) == 3);
// ```
// Sources: [@ahmedqarmout2/raylib-jai, examples/shapes/shapes_ring_drawing.jai:69], [@awayofmusic/awayofmusic, thegame_shared_library.jai:3271], [@0xab3/webrtc-jai, modules/DTLS.jai:759]
ceil :: (x: float64) -> float64 #intrinsic; @UseResult
// Rounds down to a whole number.
//
// - x: the value to round.

// The largest whole number not above `x`, as a `float` or `float64`. It rounds toward negative infinity, so `floor(-1.2)` is -2. Infinities, NaN and values already whole are returned as they are.
//
// ```jai
// assert(floor(1.8) == 1 && floor(-1.2) == -2 && floor(3.0) == 3);
// ```
// Sources: [@ahmedqarmout2/raylib-jai, examples/shapes/shapes_recursive_tree.jai:44], [@44434241/editool, utils.jai:93], [@52gearsent-svg/focus, src/main.jai:582]
floor :: (x: float64) -> float64 #intrinsic; @UseResult

// Rounds up to a whole number.
//
// - f: the value to round.

// The smallest whole number not below `x`, as a `float` or `float64`. Infinities, NaN and values already whole are returned as they are.
//
// ```jai
// assert(ceil(1.2) == 2 && ceil(-1.8) == -1 && ceil(3.0) == 3);
// ```
// Sources: [@ahmedqarmout2/raylib-jai, examples/shapes/shapes_ring_drawing.jai:69], [@awayofmusic/awayofmusic, thegame_shared_library.jai:3271], [@0xab3/webrtc-jai, modules/DTLS.jai:759]
ceil :: (f: float) -> float #intrinsic; @UseResult

// Rounds down to a whole number.
//
// - f: the value to round.

// The largest whole number not above `x`, as a `float` or `float64`. It rounds toward negative infinity, so `floor(-1.2)` is -2. Infinities, NaN and values already whole are returned as they are.
//
// ```jai
// assert(floor(1.8) == 1 && floor(-1.2) == -2 && floor(3.0) == 3);
// ```
// Sources: [@ahmedqarmout2/raylib-jai, examples/shapes/shapes_recursive_tree.jai:44], [@44434241/editool, utils.jai:93], [@52gearsent-svg/focus, src/main.jai:582]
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
// Sources: [@ahmedqarmout2/raylib-jai, examples/shapes/shapes_ellipse_collision.jai:100], [@awayofmusic/awayofmusic, thegame_math.jai:1048], [@52gearsent-svg/focus, src/platform/macos.jai:102]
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
// Sources: [@ahmedqarmout2/raylib-jai, examples/shapes/shapes_ellipse_collision.jai:100], [@awayofmusic/awayofmusic, thegame_math.jai:1048], [@52gearsent-svg/focus, src/platform/macos.jai:102]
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
// Sources: [@ahmedqarmout2/raylib-jai, examples/core/core_smooth_pixelperfect.jai:61], [@awayofmusic/awayofmusic, thegame_audio.jai:753], [@bhattaraiashish/pixl, source/scene.jai:1246]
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
// Sources: [@ahmedqarmout2/raylib-jai, examples/core/core_smooth_pixelperfect.jai:62], [@awayofmusic/awayofmusic, thegame_audio.jai:828], [@bhattaraiashish/pixl, source/scene.jai:1245]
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
// Sources: [@ahmedqarmout2/raylib-jai, examples/core/core_smooth_pixelperfect.jai:61], [@awayofmusic/awayofmusic, thegame_audio.jai:753], [@bhattaraiashish/pixl, source/scene.jai:1246]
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
// Sources: [@ahmedqarmout2/raylib-jai, examples/core/core_smooth_pixelperfect.jai:62], [@awayofmusic/awayofmusic, thegame_audio.jai:828], [@bhattaraiashish/pixl, source/scene.jai:1245]
cos :: (x: float64) -> float64 #intrinsic; @UseResult
