#import "Basic";
// The dot product of `a` and `b`.
//
// - a: the first vector.
// - b: the second vector.

// The dot product of two vectors (or two quaternions), the sum of the products of matching components. For unit vectors it is the cosine of the angle between them. Also spelled `dot`.
//
// ```jai
// assert(dot_product(xyz(1, 2, 3), xyz(4, 5, 6)) == 32);
// assert(dot(xy(1, 0), xy(0, 1)) == 0);
// ```
// Sources: [@jblow-stream-2025-09-28-kick-out-jams, 1:18:06], [@max3a3/sdl3_jacket_jai, src/sdl-examples/example_common.jai:467], [@jdiaz97/bombjai, src/gfx/camera3d.jai:20]
dot_product :: (a: Vector2, b: Vector2) -> float {
    return a.x * b.x + a.y * b.y;
} @UseResult

// The squared length of `a`. Skips the square root.
//
// - a: the vector to measure.

// The squared length of a vector, `dot(a, a)`. Cheaper than `length` for comparisons; it can overflow to infinity where `length` does not.
//
// ```jai
// assert(length_squared(xyz(1, 2, 2)) == 9);
// ```
// Sources: [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:02:03], [@jai-toolbox/math, module.jai:569], [@qiekn/jai-software-raytracer, src/sphere.jai:11]
length_squared :: inline (a: Vector2) -> float {
    return dot_product(a, a);
}

// The length of `a`. Computed in `float64` and scaled so huge or tiny components don't overflow. A
// NaN component gives NaN.
//
// - a: the vector to measure.

// The Euclidean length of a vector or quaternion. The sum of squares is scaled by the largest component first, so a vector of huge or tiny components does not overflow or underflow in the middle: `length(xy(FLOAT32_MAX, FLOAT32_MAX))` is about 4.8e38, which does not fit a `float`, so it is infinity. Any NaN component gives NaN, and an infinite one infinity (unless there is a NaN as well).
//
// ```jai
// assert(length(xy(3, 4)) == 5);
// assert(length(xyzw(1, 1, 1, 1)) == 2);
// assert(length(xyz(0, 0, 0)) == 0);
// assert(isinf(length(xy(FLOAT32_INFINITY, 1))));
// ```
// Sources: [@jai-toolbox/math, module.jai:545], [@qiekn/jai-software-raytracer, src/main.jai:25], [@carterhall/ender, main.jai:403]
length :: (a: Vector2) -> float {
    return cast(float) length_wide(a);
} @UseResult

// The absolute value. For `s8`, `s16`, `s32` and `s64` it asserts on the most negative value, which has no positive counterpart. For `float` and `float64` it clears the sign bit, so `abs(-0.0)` is +0.0, `abs(-infinity)` is infinity and a NaN keeps its payload. Vectors take the absolute value of each component.
//
// ```jai
// assert(abs(-5) == 5 && abs(7) == 7);
// assert(abs(-2.5) == 2.5);
// assert(abs(xyz(-1, 2, -3)) == xyz(1, 2, 3));
// ```
// Sources: [@jblow-stream-2019-01-29-compiler-programming-reducing-dependencies, 1:31:42], [@dinkelspiel/lavender, src/compositor/anim.jai:26], [@mimhufford/adventofcode, 2017/03.jai:19]
abs :: inline (using v: Vector2) -> Vector2 {
    return .{ abs(v.x), abs(v.y) };
} @UseResult

// Clamps to [0, 1]: `float`, `float64`, and each component of a vector. A NaN is returned as it is.
//
// ```jai
// assert(saturate(1.5) == 1 && saturate(-0.5) == 0 && saturate(0.25) == 0.25);
// assert(saturate(xyz(2, -1, 0.5)) == xyz(1, 0, 0.5));
// ```
// Sources: [@murky15/codebase, code/archive/bean_game/main.jai:270], [@jdiaz97/bombjai, src/gfx/lighting.jai:271], [@bhattaraiashish/pixl, source/scene.jai:297]
saturate :: (a: Vector2) -> Vector2 {
    return .{ saturate(a.x), saturate(a.y) };
}

// The linear interpolation `a + (b - a) * t`: `a` at `t = 0`, `b` at `t = 1`. `t` is not clamped, so values outside [0, 1] extrapolate. Works on `float`, `float64`, vectors, `Matrix3` (element by element) and quaternions (a plain component interpolation that is not normalized; see `nlerp` and `slerp`).
//
// ```jai
// assert(lerp(10.0, 20.0, 0.25) == 12.5);
// assert(lerp(10.0, 20.0, 2.0) == 30);
// assert(lerp(xyz(0, 0, 0), xyz(2, 4, 6), 0.5) == xyz(1, 2, 3));
// ```
// Sources: [@4iwen/raytracing, main.jai:32], [@jai-toolbox/math, module.jai:28], [@arjenwitteveen/jai-midi, examples/keys.jai:166]
lerp :: (a: Vector2, b: Vector2, t: float) -> Vector2 {
    return .{ lerp(a.x, b.x, t), lerp(a.y, b.y, t) };
} @UseResult

// The smaller of each pair of components.
//
// - v1: the first vector.
// - v2: the second vector.

// The component-wise minimum of two vectors. For scalars use the `min` of the `Basic` module.
//
// ```jai
// assert(min(xyz(1, 5, 3), xyz(4, 2, 6)) == xyz(1, 2, 3));
// ```
// Sources: [@commrade-goad/jai-wasm-dom, modules/HTTP_Server/linux.jai:46], [@jai-toolbox/math, axis_aligned_bounding_box.jai:57], [@loochio/jeng1, source/world.jai:327]
min :: inline (v1: Vector2, v2: Vector2) -> Vector2 {
    return .{ min(v1.x, v2.x), min(v1.y, v2.y) };
} @UseResult

// The larger of each pair of components.
//
// - v1: the first vector.
// - v2: the second vector.

// The component-wise maximum of two vectors. For scalars use the `max` of the `Basic` module.
//
// ```jai
// assert(max(xyz(1, 5, 3), xyz(4, 2, 6)) == xyz(4, 5, 6));
// ```
// Sources: [@commrade-goad/jai-wasm-dom, modules/HTTP_Server/linux.jai:45], [@jai-toolbox/math, axis_aligned_bounding_box.jai:58], [@loochio/jeng1, source/world.jai:328]
max :: inline (v1: Vector2, v2: Vector2) -> Vector2 {
    return .{ max(v1.x, v2.x), max(v1.y, v2.y) };
} @UseResult

// Returns whether every component of `a` equals the matching component of `b`.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:130], [@max3a3/sdl3_jacket_jai, src/engine/asset_baker.jai:349], [@beattiecameron/gltf_parser, example.jai:63]
operator == :: (a: Vector2, b: Vector2) -> bool {
    return a.x == b.x && a.y == b.y;
}

// Adds `a` and `b` component by component.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:207], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, axis_aligned_bounding_box.jai:121]
operator + :: (a: Vector2, b: Vector2) -> Vector2 {
    return .{ a.x + b.x, a.y + b.y };
}

// Subtracts `b` from `a` component by component.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:124], [@4iwen/raytracing, main.jai:7], [@jai-toolbox/math, axis_aligned_bounding_box.jai:29]
operator - :: (a: Vector2, b: Vector2) -> Vector2 {
    return .{ a.x - b.x, a.y - b.y };
}

// Multiplies every component of `a` by `k`. The factor can come first.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Vector2, k: float) -> Vector2 #symmetric {
    return .{ a.x * k, a.y * k };
}

// Divides every component of `a` by `k`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, module.jai:536]
operator / :: (a: Vector2, k: float) -> Vector2 {
    return .{ a.x / k, a.y / k };
}

// Multiplies `a` and `b` component by component.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Vector2, b: Vector2) -> Vector2 {
    return .{ a.x * b.x, a.y * b.y };
}

// Divides `a` by `b` component by component.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, module.jai:536]
operator / :: (a: Vector2, b: Vector2) -> Vector2 {
    return .{ a.x / b.x, a.y / b.y };
}

// Divides `k` by every component of `a`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, module.jai:536]
operator / :: (k: float, a: Vector2) -> Vector2 {
    return .{ k / a.x, k / a.y };
}

// Negates every component of `a`.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:124], [@4iwen/raytracing, main.jai:7], [@jai-toolbox/math, axis_aligned_bounding_box.jai:29]
operator - :: (a: Vector2) -> Vector2 {
    return .{ -a.x, -a.y };
}

// A vector with both components set to `x`.
//
// - x: the value for each component.

// A `Vector2` with both components set to `x`. To build one from two numbers, write `xy(x, y)` or `Vector2.{ x, y }`.
//
// ```jai
// assert(make_vector2(2) == xy(2, 2));
// ```
// Sources: [@tsoding-daily-2023-02-16-latex-best-thing-explain-computer-graphics, 1:05:25], [@autols/autolib, text_rendering.jai:141], [@ivo-balbaert/the_way_to_jai, examples/35/raylib/raymath.jai:34]
make_vector2 :: (x: float) -> Vector2 {
    return .{ x, x };
}

// Short form of `Vector2.{ x, y }`.
//
// - x: the x component.
// - y: the y component.

// Builds a `Vector2` from two components, or from one number for both.
//
// ```jai
// assert(xy(1, 2) == Vector2.{ 1, 2 } && xy(3) == xy(3, 3));
// ```
// Sources: [@grouflon/yae-jai, imgui/imgui_canvas.jai:21], [@murky15/codebase, code/archive/bean_game/main.jai:71], [@de-senk/pimp, examples/src/camera.jai:76]
xy :: (x: float, y: float) -> Vector2 {
    return .{ x, y };
}

// A vector with both components set to `x`.
//
// - x: the value for each component.

// Builds a `Vector2` from two components, or from one number for both.
//
// ```jai
// assert(xy(1, 2) == Vector2.{ 1, 2 } && xy(3) == xy(3, 3));
// ```
// Sources: [@grouflon/yae-jai, imgui/imgui_canvas.jai:21], [@murky15/codebase, code/archive/bean_game/main.jai:71], [@de-senk/pimp, examples/src/camera.jai:76]
xy :: (x: float) -> Vector2 {
    return make_vector2(x);
}

// Scales every component of `v` by `f`.
//
// - v: the vector to scale.
// - f: the scale factor.

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@max3a3/sdl3_jacket_jai, src/sdl-examples/depth_array.jai:344], [@bsalmon842/bs_modules, Matrices/module.jai:39]
multiply :: (v: Vector2, f: float) -> Vector2 {
    return v * f;
}

// The squared distance between two points. Skips the square root.
//
// - a: the first point.
// - b: the second point.

// The squared distance between two points, `length_squared(a - b)`.
//
// ```jai
// assert(distance_squared(xy(1, 1), xy(4, 5)) == 25);
// ```
// Sources: [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:02:03], [@jblow-stream-2021-07-24-soko-ban, 0:51:07], [@grouflon/yae-jai, math/collision.jai:24]
distance_squared :: inline (a: Vector2, b: Vector2) -> float {
    return length_squared(a - b);
}

// `v` scaled to length 1. A zero vector is returned unchanged.
//
// - v: the vector to scale.

// `v` scaled to length 1, or `v` unchanged when it is zero (a zero vector has no direction, so it is returned as it is, signs of zero kept). Works at full precision for very small and very large components, which a plain divide by `length` would overflow or flush to zero. To also get the old length, or to supply a fallback, use `normalize`.
//
// ```jai
// assert(unit_vector(xyz(0, 0, 5)) == xyz(0, 0, 1));
// assert(unit_vector(xyz(0, 0, 0)) == xyz(0, 0, 0));
// n := unit_vector(xy(3, 4));
// assert(abs(n.x - 0.6) < 0.00001 && abs(n.y - 0.8) < 0.00001);
// ```
// Sources: [@jblow-2023-05-09-improving-invaders, 0:25:04], [@murky15/codebase, code/archive/bean_game/main.jai:871], [@qiekn/jai-software-raytracer, src/camera.jai:65]
unit_vector :: (v: Vector2) -> Vector2 {
    return unit_vector_wide(v);
} @UseResult

// The distance between two points.
//
// - a: the first point.
// - b: the second point.

// The distance between two points, `length(a - b)`.
//
// ```jai
// assert(distance(xyz(1, 1, 1), xyz(1, 4, 5)) == 5);
// ```
// Sources: [@jblow-stream-2021-07-04-aggro-situation, 0:13:43], [@murky15/codebase, code/archive/bean_game/map_and_menu.jai:540], [@rydawge/jaivox, src/game/entities/voxel_world.jai:32]
distance :: (a: Vector2, b: Vector2) -> float {
    return length(a - b);
}

// The dot product of `a` and `b`.
//
// - a: the first vector.
// - b: the second vector.

// The dot product of two vectors (or two quaternions), the sum of the products of matching components. For unit vectors it is the cosine of the angle between them. Also spelled `dot`.
//
// ```jai
// assert(dot_product(xyz(1, 2, 3), xyz(4, 5, 6)) == 32);
// assert(dot(xy(1, 0), xy(0, 1)) == 0);
// ```
// Sources: [@jblow-stream-2025-09-28-kick-out-jams, 1:18:06], [@max3a3/sdl3_jacket_jai, src/sdl-examples/example_common.jai:467], [@jdiaz97/bombjai, src/gfx/camera3d.jai:20]
dot_product :: (a: Vector3, b: Vector3) -> float {
    return a.x * b.x + a.y * b.y + a.z * b.z;
} @UseResult

// The squared length of `a`. Skips the square root.
//
// - a: the vector to measure.

// The squared length of a vector, `dot(a, a)`. Cheaper than `length` for comparisons; it can overflow to infinity where `length` does not.
//
// ```jai
// assert(length_squared(xyz(1, 2, 2)) == 9);
// ```
// Sources: [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:02:03], [@jai-toolbox/math, module.jai:569], [@qiekn/jai-software-raytracer, src/sphere.jai:11]
length_squared :: inline (a: Vector3) -> float {
    return dot_product(a, a);
}

// The length of `a`. Computed in `float64` and scaled so huge or tiny components don't overflow. A
// NaN component gives NaN.
//
// - a: the vector to measure.

// The Euclidean length of a vector or quaternion. The sum of squares is scaled by the largest component first, so a vector of huge or tiny components does not overflow or underflow in the middle: `length(xy(FLOAT32_MAX, FLOAT32_MAX))` is about 4.8e38, which does not fit a `float`, so it is infinity. Any NaN component gives NaN, and an infinite one infinity (unless there is a NaN as well).
//
// ```jai
// assert(length(xy(3, 4)) == 5);
// assert(length(xyzw(1, 1, 1, 1)) == 2);
// assert(length(xyz(0, 0, 0)) == 0);
// assert(isinf(length(xy(FLOAT32_INFINITY, 1))));
// ```
// Sources: [@jai-toolbox/math, module.jai:545], [@qiekn/jai-software-raytracer, src/main.jai:25], [@carterhall/ender, main.jai:403]
length :: (a: Vector3) -> float {
    return cast(float) length_wide(a);
} @UseResult

// The absolute value. For `s8`, `s16`, `s32` and `s64` it asserts on the most negative value, which has no positive counterpart. For `float` and `float64` it clears the sign bit, so `abs(-0.0)` is +0.0, `abs(-infinity)` is infinity and a NaN keeps its payload. Vectors take the absolute value of each component.
//
// ```jai
// assert(abs(-5) == 5 && abs(7) == 7);
// assert(abs(-2.5) == 2.5);
// assert(abs(xyz(-1, 2, -3)) == xyz(1, 2, 3));
// ```
// Sources: [@jblow-stream-2019-01-29-compiler-programming-reducing-dependencies, 1:31:42], [@dinkelspiel/lavender, src/compositor/anim.jai:26], [@mimhufford/adventofcode, 2017/03.jai:19]
abs :: inline (using v: Vector3) -> Vector3 {
    return .{ abs(v.x), abs(v.y), abs(v.z) };
} @UseResult

// Clamps to [0, 1]: `float`, `float64`, and each component of a vector. A NaN is returned as it is.
//
// ```jai
// assert(saturate(1.5) == 1 && saturate(-0.5) == 0 && saturate(0.25) == 0.25);
// assert(saturate(xyz(2, -1, 0.5)) == xyz(1, 0, 0.5));
// ```
// Sources: [@murky15/codebase, code/archive/bean_game/main.jai:270], [@jdiaz97/bombjai, src/gfx/lighting.jai:271], [@bhattaraiashish/pixl, source/scene.jai:297]
saturate :: (a: Vector3) -> Vector3 {
    return .{ saturate(a.x), saturate(a.y), saturate(a.z) };
}

// The linear interpolation `a + (b - a) * t`: `a` at `t = 0`, `b` at `t = 1`. `t` is not clamped, so values outside [0, 1] extrapolate. Works on `float`, `float64`, vectors, `Matrix3` (element by element) and quaternions (a plain component interpolation that is not normalized; see `nlerp` and `slerp`).
//
// ```jai
// assert(lerp(10.0, 20.0, 0.25) == 12.5);
// assert(lerp(10.0, 20.0, 2.0) == 30);
// assert(lerp(xyz(0, 0, 0), xyz(2, 4, 6), 0.5) == xyz(1, 2, 3));
// ```
// Sources: [@4iwen/raytracing, main.jai:32], [@jai-toolbox/math, module.jai:28], [@arjenwitteveen/jai-midi, examples/keys.jai:166]
lerp :: (a: Vector3, b: Vector3, t: float) -> Vector3 {
    return .{ lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.z, b.z, t) };
} @UseResult

// The smaller of each pair of components.
//
// - v1: the first vector.
// - v2: the second vector.

// The component-wise minimum of two vectors. For scalars use the `min` of the `Basic` module.
//
// ```jai
// assert(min(xyz(1, 5, 3), xyz(4, 2, 6)) == xyz(1, 2, 3));
// ```
// Sources: [@commrade-goad/jai-wasm-dom, modules/HTTP_Server/linux.jai:46], [@jai-toolbox/math, axis_aligned_bounding_box.jai:57], [@loochio/jeng1, source/world.jai:327]
min :: inline (v1: Vector3, v2: Vector3) -> Vector3 {
    return .{ min(v1.x, v2.x), min(v1.y, v2.y), min(v1.z, v2.z) };
} @UseResult

// The larger of each pair of components.
//
// - v1: the first vector.
// - v2: the second vector.

// The component-wise maximum of two vectors. For scalars use the `max` of the `Basic` module.
//
// ```jai
// assert(max(xyz(1, 5, 3), xyz(4, 2, 6)) == xyz(4, 5, 6));
// ```
// Sources: [@commrade-goad/jai-wasm-dom, modules/HTTP_Server/linux.jai:45], [@jai-toolbox/math, axis_aligned_bounding_box.jai:58], [@loochio/jeng1, source/world.jai:328]
max :: inline (v1: Vector3, v2: Vector3) -> Vector3 {
    return .{ max(v1.x, v2.x), max(v1.y, v2.y), max(v1.z, v2.z) };
} @UseResult

// Returns whether every component of `a` equals the matching component of `b`.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:130], [@max3a3/sdl3_jacket_jai, src/engine/asset_baker.jai:349], [@beattiecameron/gltf_parser, example.jai:63]
operator == :: (a: Vector3, b: Vector3) -> bool {
    return a.x == b.x && a.y == b.y && a.z == b.z;
}

// Adds `a` and `b` component by component.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:207], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, axis_aligned_bounding_box.jai:121]
operator + :: (a: Vector3, b: Vector3) -> Vector3 {
    return .{ a.x + b.x, a.y + b.y, a.z + b.z };
}

// Subtracts `b` from `a` component by component.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:124], [@4iwen/raytracing, main.jai:7], [@jai-toolbox/math, axis_aligned_bounding_box.jai:29]
operator - :: (a: Vector3, b: Vector3) -> Vector3 {
    return .{ a.x - b.x, a.y - b.y, a.z - b.z };
}

// Multiplies every component of `a` by `b`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Vector3, b: float) -> Vector3 {
    return .{ a.x * b, a.y * b, a.z * b };
}

// Divides every component of `a` by `b`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, module.jai:536]
operator / :: (a: Vector3, b: float) -> Vector3 {
    return .{ a.x / b, a.y / b, a.z / b };
}

// Multiplies `a` and `b` component by component.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Vector3, b: Vector3) -> Vector3 {
    return .{ a.x * b.x, a.y * b.y, a.z * b.z };
}

// Divides `a` by `b` component by component.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, module.jai:536]
operator / :: (a: Vector3, b: Vector3) -> Vector3 {
    return .{ a.x / b.x, a.y / b.y, a.z / b.z };
}

// Divides `k` by every component of `a`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, module.jai:536]
operator / :: (k: float, a: Vector3) -> Vector3 {
    return .{ k / a.x, k / a.y, k / a.z };
}

// Negates every component of `a`.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:124], [@4iwen/raytracing, main.jai:7], [@jai-toolbox/math, axis_aligned_bounding_box.jai:29]
operator - :: (a: Vector3) -> Vector3 {
    return .{ -a.x, -a.y, -a.z };
}

// Multiplies every component of `a` by `b`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (b: float, a: Vector3) -> Vector3 {
    return a * b;
}

// A float64 scale factor is narrowed to float32.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Vector3, k: float64) -> Vector3 {
    return a * cast(float) k;
}

// The same as the `float64` overload above, with the factor first.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (k: float64, a: Vector3) -> Vector3 {
    return a * cast(float) k;
}

// A vector with all three components set to `x`.
//
// - x: the value for each component.

// A `Vector3` with all components set to `x`, or one built from an array of three floats, or from a `Vector2` and a `z`. To build one from three numbers, write `xyz(x, y, z)` or `Vector3.{ x, y, z }`.
//
// ```jai
// assert(make_vector3(2) == xyz(2, 2, 2));
// assert(make_vector3(xy(1, 2), 3) == xyz(1, 2, 3));
// ```
// Sources: [@beattiecameron/gltf_parser, example.jai:63], [@bsalmon842/bs_modules, gltf_parser/module.jai:1357], [@sjbarras/gltf_parser, example.jai:63]
make_vector3 :: (x: float) -> Vector3 {
    return .{ x, x, x };
}

// Short form of `Vector3.{ x, y, z }`.
//
// - x: the x component.
// - y: the y component.
// - z: the z component.

// Builds a `Vector3` from three components, from one number for all three, from an array of three floats, or from a `Vector2` and a `z`.
//
// ```jai
// assert(xyz(1, 2, 3) == Vector3.{ 1, 2, 3 } && xyz(4) == xyz(4, 4, 4));
// assert(xyz(xy(1, 2), 3) == xyz(1, 2, 3));
// ```
// Sources: [@kujukuju/kodajai, src/2d/Camera2.jai:13], [@max3a3/sdl3_jacket_jai, src/sdl-examples/textured_animated_quad.jai:22], [@apilatosba/nvidia_sadeg, modules/osor_vulkan/example/src/main.jai:225]
xyz :: (x: float, y: float, z: float) -> Vector3 {
    return .{ x, y, z };
}

// A vector with all three components set to `x`.
//
// - x: the value for each component.

// Builds a `Vector3` from three components, from one number for all three, from an array of three floats, or from a `Vector2` and a `z`.
//
// ```jai
// assert(xyz(1, 2, 3) == Vector3.{ 1, 2, 3 } && xyz(4) == xyz(4, 4, 4));
// assert(xyz(xy(1, 2), 3) == xyz(1, 2, 3));
// ```
// Sources: [@kujukuju/kodajai, src/2d/Camera2.jai:13], [@max3a3/sdl3_jacket_jai, src/sdl-examples/textured_animated_quad.jai:22], [@apilatosba/nvidia_sadeg, modules/osor_vulkan/example/src/main.jai:225]
xyz :: (x: float) -> Vector3 {
    return make_vector3(x);
}

// Scales every component of `v` by `f`.
//
// - v: the vector to scale.
// - f: the scale factor.

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@max3a3/sdl3_jacket_jai, src/sdl-examples/depth_array.jai:344], [@bsalmon842/bs_modules, Matrices/module.jai:39]
multiply :: (v: Vector3, f: float) -> Vector3 {
    return v * f;
}

// The squared distance between two points. Skips the square root.
//
// - a: the first point.
// - b: the second point.

// The squared distance between two points, `length_squared(a - b)`.
//
// ```jai
// assert(distance_squared(xy(1, 1), xy(4, 5)) == 25);
// ```
// Sources: [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:02:03], [@jblow-stream-2021-07-24-soko-ban, 0:51:07], [@grouflon/yae-jai, math/collision.jai:24]
distance_squared :: inline (a: Vector3, b: Vector3) -> float {
    return length_squared(a - b);
}

// `v` scaled to length 1. A zero vector is returned unchanged.
//
// - v: the vector to scale.

// `v` scaled to length 1, or `v` unchanged when it is zero (a zero vector has no direction, so it is returned as it is, signs of zero kept). Works at full precision for very small and very large components, which a plain divide by `length` would overflow or flush to zero. To also get the old length, or to supply a fallback, use `normalize`.
//
// ```jai
// assert(unit_vector(xyz(0, 0, 5)) == xyz(0, 0, 1));
// assert(unit_vector(xyz(0, 0, 0)) == xyz(0, 0, 0));
// n := unit_vector(xy(3, 4));
// assert(abs(n.x - 0.6) < 0.00001 && abs(n.y - 0.8) < 0.00001);
// ```
// Sources: [@jblow-2023-05-09-improving-invaders, 0:25:04], [@murky15/codebase, code/archive/bean_game/main.jai:871], [@qiekn/jai-software-raytracer, src/camera.jai:65]
unit_vector :: (v: Vector3) -> Vector3 {
    return unit_vector_wide(v);
} @UseResult

// The distance between two points.
//
// - a: the first point.
// - b: the second point.

// The distance between two points, `length(a - b)`.
//
// ```jai
// assert(distance(xyz(1, 1, 1), xyz(1, 4, 5)) == 5);
// ```
// Sources: [@jblow-stream-2021-07-04-aggro-situation, 0:13:43], [@murky15/codebase, code/archive/bean_game/map_and_menu.jai:540], [@rydawge/jaivox, src/game/entities/voxel_world.jai:32]
distance :: (a: Vector3, b: Vector3) -> float {
    return length(a - b);
}

// The dot product of `a` and `b`.
//
// - a: the first vector.
// - b: the second vector.

// The dot product of two vectors (or two quaternions), the sum of the products of matching components. For unit vectors it is the cosine of the angle between them. Also spelled `dot`.
//
// ```jai
// assert(dot_product(xyz(1, 2, 3), xyz(4, 5, 6)) == 32);
// assert(dot(xy(1, 0), xy(0, 1)) == 0);
// ```
// Sources: [@jblow-stream-2025-09-28-kick-out-jams, 1:18:06], [@max3a3/sdl3_jacket_jai, src/sdl-examples/example_common.jai:467], [@jdiaz97/bombjai, src/gfx/camera3d.jai:20]
dot_product :: (a: Vector4, b: Vector4) -> float {
    return a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w;
} @UseResult

// The squared length of `a`. Skips the square root.
//
// - a: the vector to measure.

// The squared length of a vector, `dot(a, a)`. Cheaper than `length` for comparisons; it can overflow to infinity where `length` does not.
//
// ```jai
// assert(length_squared(xyz(1, 2, 2)) == 9);
// ```
// Sources: [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:02:03], [@jai-toolbox/math, module.jai:569], [@qiekn/jai-software-raytracer, src/sphere.jai:11]
length_squared :: inline (a: Vector4) -> float {
    return dot_product(a, a);
}

// The length of `a`. Computed in `float64` and scaled so huge or tiny components don't overflow. A
// NaN component gives NaN.
//
// - a: the vector to measure.

// The Euclidean length of a vector or quaternion. The sum of squares is scaled by the largest component first, so a vector of huge or tiny components does not overflow or underflow in the middle: `length(xy(FLOAT32_MAX, FLOAT32_MAX))` is about 4.8e38, which does not fit a `float`, so it is infinity. Any NaN component gives NaN, and an infinite one infinity (unless there is a NaN as well).
//
// ```jai
// assert(length(xy(3, 4)) == 5);
// assert(length(xyzw(1, 1, 1, 1)) == 2);
// assert(length(xyz(0, 0, 0)) == 0);
// assert(isinf(length(xy(FLOAT32_INFINITY, 1))));
// ```
// Sources: [@jai-toolbox/math, module.jai:545], [@qiekn/jai-software-raytracer, src/main.jai:25], [@carterhall/ender, main.jai:403]
length :: (a: Vector4) -> float {
    return cast(float) length_wide(a);
} @UseResult

// The absolute value. For `s8`, `s16`, `s32` and `s64` it asserts on the most negative value, which has no positive counterpart. For `float` and `float64` it clears the sign bit, so `abs(-0.0)` is +0.0, `abs(-infinity)` is infinity and a NaN keeps its payload. Vectors take the absolute value of each component.
//
// ```jai
// assert(abs(-5) == 5 && abs(7) == 7);
// assert(abs(-2.5) == 2.5);
// assert(abs(xyz(-1, 2, -3)) == xyz(1, 2, 3));
// ```
// Sources: [@jblow-stream-2019-01-29-compiler-programming-reducing-dependencies, 1:31:42], [@dinkelspiel/lavender, src/compositor/anim.jai:26], [@mimhufford/adventofcode, 2017/03.jai:19]
abs :: inline (using v: Vector4) -> Vector4 {
    return .{ abs(v.x), abs(v.y), abs(v.z), abs(v.w) };
} @UseResult

// Clamps to [0, 1]: `float`, `float64`, and each component of a vector. A NaN is returned as it is.
//
// ```jai
// assert(saturate(1.5) == 1 && saturate(-0.5) == 0 && saturate(0.25) == 0.25);
// assert(saturate(xyz(2, -1, 0.5)) == xyz(1, 0, 0.5));
// ```
// Sources: [@murky15/codebase, code/archive/bean_game/main.jai:270], [@jdiaz97/bombjai, src/gfx/lighting.jai:271], [@bhattaraiashish/pixl, source/scene.jai:297]
saturate :: (a: Vector4) -> Vector4 {
    return .{ saturate(a.x), saturate(a.y), saturate(a.z), saturate(a.w) };
}

// The linear interpolation `a + (b - a) * t`: `a` at `t = 0`, `b` at `t = 1`. `t` is not clamped, so values outside [0, 1] extrapolate. Works on `float`, `float64`, vectors, `Matrix3` (element by element) and quaternions (a plain component interpolation that is not normalized; see `nlerp` and `slerp`).
//
// ```jai
// assert(lerp(10.0, 20.0, 0.25) == 12.5);
// assert(lerp(10.0, 20.0, 2.0) == 30);
// assert(lerp(xyz(0, 0, 0), xyz(2, 4, 6), 0.5) == xyz(1, 2, 3));
// ```
// Sources: [@4iwen/raytracing, main.jai:32], [@jai-toolbox/math, module.jai:28], [@arjenwitteveen/jai-midi, examples/keys.jai:166]
lerp :: (a: Vector4, b: Vector4, t: float) -> Vector4 {
    return .{ lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.z, b.z, t), lerp(a.w, b.w, t) };
} @UseResult

// The smaller of each pair of components.
//
// - v1: the first vector.
// - v2: the second vector.

// The component-wise minimum of two vectors. For scalars use the `min` of the `Basic` module.
//
// ```jai
// assert(min(xyz(1, 5, 3), xyz(4, 2, 6)) == xyz(1, 2, 3));
// ```
// Sources: [@commrade-goad/jai-wasm-dom, modules/HTTP_Server/linux.jai:46], [@jai-toolbox/math, axis_aligned_bounding_box.jai:57], [@loochio/jeng1, source/world.jai:327]
min :: inline (v1: Vector4, v2: Vector4) -> Vector4 {
    return .{ min(v1.x, v2.x), min(v1.y, v2.y), min(v1.z, v2.z), min(v1.w, v2.w) };
} @UseResult

// The larger of each pair of components.
//
// - v1: the first vector.
// - v2: the second vector.

// The component-wise maximum of two vectors. For scalars use the `max` of the `Basic` module.
//
// ```jai
// assert(max(xyz(1, 5, 3), xyz(4, 2, 6)) == xyz(4, 5, 6));
// ```
// Sources: [@commrade-goad/jai-wasm-dom, modules/HTTP_Server/linux.jai:45], [@jai-toolbox/math, axis_aligned_bounding_box.jai:58], [@loochio/jeng1, source/world.jai:328]
max :: inline (v1: Vector4, v2: Vector4) -> Vector4 {
    return .{ max(v1.x, v2.x), max(v1.y, v2.y), max(v1.z, v2.z), max(v1.w, v2.w) };
} @UseResult

// Returns whether every component of `a` equals the matching component of `b`.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:130], [@max3a3/sdl3_jacket_jai, src/engine/asset_baker.jai:349], [@beattiecameron/gltf_parser, example.jai:63]
operator == :: (a: Vector4, b: Vector4) -> bool {
    return a.x == b.x && a.y == b.y && a.z == b.z && a.w == b.w;
}

// Adds `a` and `b` component by component.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:207], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, axis_aligned_bounding_box.jai:121]
operator + :: (a: Vector4, b: Vector4) -> Vector4 {
    return .{ a.x + b.x, a.y + b.y, a.z + b.z, a.w + b.w };
}

// Subtracts `b` from `a` component by component.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:124], [@4iwen/raytracing, main.jai:7], [@jai-toolbox/math, axis_aligned_bounding_box.jai:29]
operator - :: (a: Vector4, b: Vector4) -> Vector4 {
    return .{ a.x - b.x, a.y - b.y, a.z - b.z, a.w - b.w };
}

// Multiplies every component of `a` by `b`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Vector4, b: float) -> Vector4 {
    return .{ a.x * b, a.y * b, a.z * b, a.w * b };
}

// Divides every component of `a` by `b`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, module.jai:536]
operator / :: (a: Vector4, b: float) -> Vector4 {
    return .{ a.x / b, a.y / b, a.z / b, a.w / b };
}

// Multiplies `a` and `b` component by component.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Vector4, b: Vector4) -> Vector4 {
    return .{ a.x * b.x, a.y * b.y, a.z * b.z, a.w * b.w };
}

// Divides `a` by `b` component by component.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, module.jai:536]
operator / :: (a: Vector4, b: Vector4) -> Vector4 {
    return .{ a.x / b.x, a.y / b.y, a.z / b.z, a.w / b.w };
}

// Divides `k` by every component of `a`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, module.jai:536]
operator / :: (k: float, a: Vector4) -> Vector4 {
    return .{ k / a.x, k / a.y, k / a.z, k / a.w };
}

// Negates every component of `a`.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:124], [@4iwen/raytracing, main.jai:7], [@jai-toolbox/math, axis_aligned_bounding_box.jai:29]
operator - :: (a: Vector4) -> Vector4 {
    return .{ -a.x, -a.y, -a.z, -a.w };
}

// Multiplies every component of `a` by `b`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (b: float, a: Vector4) -> Vector4 {
    return a * b;
}

// A vector with all four components set to `x`.
//
// - x: the value for each component.

// A `Vector4` with all components set to `x`, or one built from a `Vector3` and a `w`, or a `Vector2` and a `z` and `w`. To build one from four numbers, write `xyzw(x, y, z, w)` or `Vector4.{ x, y, z, w }`.
//
// ```jai
// assert(make_vector4(1) == xyzw(1, 1, 1, 1));
// assert(make_vector4(xyz(1, 2, 3), 1) == xyzw(1, 2, 3, 1));
// ```
// Sources: [@jblow-2017-08-04-slideshow-program-part-2-input-handling, 0:07:17], [@irvingwash/metal, source/developer/debug_drawing.jai:169], [@ivo-balbaert/the_way_to_jai, examples/33/33.2B_bouncing_square.jai:60]
make_vector4 :: (x: float) -> Vector4 {
    return .{ x, x, x, x };
}

// Short form of `Vector4.{ x, y, z, w }`.
//
// - x: the x component.
// - y: the y component.
// - z: the z component.
// - w: the w component.

// Builds a `Vector4` from four components, from one number for all four, from a `Vector3` and a `w`, or from a `Vector2` plus `z` and `w`.
//
// ```jai
// assert(xyzw(1, 2, 3, 4) == Vector4.{ 1, 2, 3, 4 });
// assert(xyzw(xy(1, 2), 3, 4) == xyzw(1, 2, 3, 4));
// ```
// Sources: [@kooparse/ui_builder, demo/demo.jai:652], [@kooparse/pixel_maker, demo/demo.jai:122], [@de-senk/pimp, examples/src/draw_commands.jai:824]
xyzw :: (x: float, y: float, z: float, w: float) -> Vector4 {
    return .{ x, y, z, w };
}

// A vector with all four components set to `x`.
//
// - x: the value for each component.

// Builds a `Vector4` from four components, from one number for all four, from a `Vector3` and a `w`, or from a `Vector2` plus `z` and `w`.
//
// ```jai
// assert(xyzw(1, 2, 3, 4) == Vector4.{ 1, 2, 3, 4 });
// assert(xyzw(xy(1, 2), 3, 4) == xyzw(1, 2, 3, 4));
// ```
// Sources: [@kooparse/ui_builder, demo/demo.jai:652], [@kooparse/pixel_maker, demo/demo.jai:122], [@de-senk/pimp, examples/src/draw_commands.jai:824]
xyzw :: (x: float) -> Vector4 {
    return make_vector4(x);
}

// Scales every component of `v` by `f`.
//
// - v: the vector to scale.
// - f: the scale factor.

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@max3a3/sdl3_jacket_jai, src/sdl-examples/depth_array.jai:344], [@bsalmon842/bs_modules, Matrices/module.jai:39]
multiply :: (v: Vector4, f: float) -> Vector4 {
    return v * f;
}

// The squared distance between two points. Skips the square root.
//
// - a: the first point.
// - b: the second point.

// The squared distance between two points, `length_squared(a - b)`.
//
// ```jai
// assert(distance_squared(xy(1, 1), xy(4, 5)) == 25);
// ```
// Sources: [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:02:03], [@jblow-stream-2021-07-24-soko-ban, 0:51:07], [@grouflon/yae-jai, math/collision.jai:24]
distance_squared :: inline (a: Vector4, b: Vector4) -> float {
    return length_squared(a - b);
}

// `v` scaled to length 1. A zero vector is returned unchanged.
//
// - v: the vector to scale.

// `v` scaled to length 1, or `v` unchanged when it is zero (a zero vector has no direction, so it is returned as it is, signs of zero kept). Works at full precision for very small and very large components, which a plain divide by `length` would overflow or flush to zero. To also get the old length, or to supply a fallback, use `normalize`.
//
// ```jai
// assert(unit_vector(xyz(0, 0, 5)) == xyz(0, 0, 1));
// assert(unit_vector(xyz(0, 0, 0)) == xyz(0, 0, 0));
// n := unit_vector(xy(3, 4));
// assert(abs(n.x - 0.6) < 0.00001 && abs(n.y - 0.8) < 0.00001);
// ```
// Sources: [@jblow-2023-05-09-improving-invaders, 0:25:04], [@murky15/codebase, code/archive/bean_game/main.jai:871], [@qiekn/jai-software-raytracer, src/camera.jai:65]
unit_vector :: (v: Vector4) -> Vector4 {
    return unit_vector_wide(v);
} @UseResult

// The distance between two points.
//
// - a: the first point.
// - b: the second point.

// The distance between two points, `length(a - b)`.
//
// ```jai
// assert(distance(xyz(1, 1, 1), xyz(1, 4, 5)) == 5);
// ```
// Sources: [@jblow-stream-2021-07-04-aggro-situation, 0:13:43], [@murky15/codebase, code/archive/bean_game/map_and_menu.jai:540], [@rydawge/jaivox, src/game/entities/voxel_world.jai:32]
distance :: (a: Vector4, b: Vector4) -> float {
    return length(a - b);
}

// The same procedure as `xyz`, named for colors: red, green and blue as a `Vector3`.
//
// ```jai
// assert(rgb(1, 0.5, 0) == xyz(1, 0.5, 0));
// ```
// Sources: [@gorevojd/my-jai-math, colors.jai:221], [@clorl/graph.jai, main.jai:43], [@byteron/zeon, modules/Engine/render.jai:2142]
rgb :: xyz;
// The same procedure as `xyzw`, named for colors: red, green, blue and alpha as a `Vector4`.
//
// ```jai
// assert(rgba(1, 0, 0, 1) == xyzw(1, 0, 0, 1));
// ```
// Sources: [@apilatosba/vulkanjaiimguibackend, examples/imgui_inspector.jai:182], [@dbechrd/jai-simpler, color.jai:186], [@bsalmon842/bs_modules, ImGui_1_9/examples/imgui_inspector.jai:178]
rgba :: xyzw;

// Scales `*v` to length 1 in place and returns its old length. A length at or below `epsilon` is
// treated as zero: `*v` becomes `fallback` and that length is still returned.
//
// - v: the vector to normalize.
// - epsilon: lengths up to this value count as zero.
// - fallback: what `*v` is set to when the length counts as zero.

// Scales a vector or quaternion to length 1. Given a pointer it normalizes in place and returns the length it had; given a value it returns the normalized copy.
//
// If the length is not above `epsilon` (default 0, so only an exactly zero length), the vector is not scaled: it is replaced by `fallback` (default all zeros). The comparison is against the rounded `float` length. Components are scaled at `float64` precision, so tiny and huge vectors keep their direction. A `Plane3` is normalized by its normal's length, so the normal is unit length and the plane stays the same plane.
//
// ```jai
// v := xyz(0, 3, 4);
// n := normalize(*v);
// assert(n == 5 && v == xyz(0, 0.6, 0.8));
// assert(normalize(xy(0, 2)) == xy(0, 1));
// w := xy(0, 0);
// normalize(*w, fallback = xy(1, 0));
// assert(w == xy(1, 0));
// ```
// Sources: [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:02:03], [@jblow-stream-2023-12-18-game-n-compiler, 2:33:56], [@4iwen/raytracing, main.jai:23]
normalize :: (v: *$T/MyVectors, epsilon := 0.0, fallback := T.{}) -> float {
    wide := length_wide(v.*);
    n := cast(float) wide;

    if n <= epsilon v.* = fallback;
    else {
        for *x: v.component x.* = cast(float) (cast(float64) x.* / wide);
    }

    return n;
}

// Returns a copy of `v` scaled to length 1. A length at or below `epsilon` is treated as zero and
// `fallback` is returned instead.
//
// - v: the vector to normalize.
// - epsilon: lengths up to this value count as zero.
// - fallback: what is returned when the length counts as zero.

// Scales a vector or quaternion to length 1. Given a pointer it normalizes in place and returns the length it had; given a value it returns the normalized copy.
//
// If the length is not above `epsilon` (default 0, so only an exactly zero length), the vector is not scaled: it is replaced by `fallback` (default all zeros). The comparison is against the rounded `float` length. Components are scaled at `float64` precision, so tiny and huge vectors keep their direction. A `Plane3` is normalized by its normal's length, so the normal is unit length and the plane stays the same plane.
//
// ```jai
// v := xyz(0, 3, 4);
// n := normalize(*v);
// assert(n == 5 && v == xyz(0, 0.6, 0.8));
// assert(normalize(xy(0, 2)) == xy(0, 1));
// w := xy(0, 0);
// normalize(*w, fallback = xy(1, 0));
// assert(w == xy(1, 0));
// ```
// Sources: [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:02:03], [@jblow-stream-2023-12-18-game-n-compiler, 2:33:56], [@4iwen/raytracing, main.jai:23]
normalize :: (v: $T/MyVectors, epsilon := 0.0, fallback := T.{}) -> T {
    r := v;
    normalize(*r, epsilon, fallback);
    return r;
} @UseResult

// A vector from an array of x, y, z.
//
// - c: the three components, in x, y, z order.

// A `Vector3` with all components set to `x`, or one built from an array of three floats, or from a `Vector2` and a `z`. To build one from three numbers, write `xyz(x, y, z)` or `Vector3.{ x, y, z }`.
//
// ```jai
// assert(make_vector3(2) == xyz(2, 2, 2));
// assert(make_vector3(xy(1, 2), 3) == xyz(1, 2, 3));
// ```
// Sources: [@beattiecameron/gltf_parser, example.jai:63], [@bsalmon842/bs_modules, gltf_parser/module.jai:1357], [@sjbarras/gltf_parser, example.jai:63]
make_vector3 :: (c: [3] float) -> Vector3 {
    return .{ c[0], c[1], c[2] };
}

// Extends a `Vector2` with a z component.
//
// - v: supplies x and y.
// - z: the z component.

// A `Vector3` with all components set to `x`, or one built from an array of three floats, or from a `Vector2` and a `z`. To build one from three numbers, write `xyz(x, y, z)` or `Vector3.{ x, y, z }`.
//
// ```jai
// assert(make_vector3(2) == xyz(2, 2, 2));
// assert(make_vector3(xy(1, 2), 3) == xyz(1, 2, 3));
// ```
// Sources: [@beattiecameron/gltf_parser, example.jai:63], [@bsalmon842/bs_modules, gltf_parser/module.jai:1357], [@sjbarras/gltf_parser, example.jai:63]
make_vector3 :: (using v: Vector2, z: float) -> Vector3 {
    return .{ x, y, z };
}

// A vector from an array of x, y, z.
//
// - c: the three components, in x, y, z order.

// Builds a `Vector3` from three components, from one number for all three, from an array of three floats, or from a `Vector2` and a `z`.
//
// ```jai
// assert(xyz(1, 2, 3) == Vector3.{ 1, 2, 3 } && xyz(4) == xyz(4, 4, 4));
// assert(xyz(xy(1, 2), 3) == xyz(1, 2, 3));
// ```
// Sources: [@kujukuju/kodajai, src/2d/Camera2.jai:13], [@max3a3/sdl3_jacket_jai, src/sdl-examples/textured_animated_quad.jai:22], [@apilatosba/nvidia_sadeg, modules/osor_vulkan/example/src/main.jai:225]
xyz :: (c: [3] float) -> Vector3 {
    return make_vector3(c);
}

// Extends a `Vector2` with a z component.
//
// - v: supplies x and y.
// - z: the z component.

// Builds a `Vector3` from three components, from one number for all three, from an array of three floats, or from a `Vector2` and a `z`.
//
// ```jai
// assert(xyz(1, 2, 3) == Vector3.{ 1, 2, 3 } && xyz(4) == xyz(4, 4, 4));
// assert(xyz(xy(1, 2), 3) == xyz(1, 2, 3));
// ```
// Sources: [@kujukuju/kodajai, src/2d/Camera2.jai:13], [@max3a3/sdl3_jacket_jai, src/sdl-examples/textured_animated_quad.jai:22], [@apilatosba/nvidia_sadeg, modules/osor_vulkan/example/src/main.jai:225]
xyz :: (using v: Vector2, z: float) -> Vector3 {
    return make_vector3(v, z);
}

// Extends a `Vector2` with z and w components.
//
// - v: supplies x and y.
// - z: the z component.
// - w: the w component.

// A `Vector4` with all components set to `x`, or one built from a `Vector3` and a `w`, or a `Vector2` and a `z` and `w`. To build one from four numbers, write `xyzw(x, y, z, w)` or `Vector4.{ x, y, z, w }`.
//
// ```jai
// assert(make_vector4(1) == xyzw(1, 1, 1, 1));
// assert(make_vector4(xyz(1, 2, 3), 1) == xyzw(1, 2, 3, 1));
// ```
// Sources: [@jblow-2017-08-04-slideshow-program-part-2-input-handling, 0:07:17], [@irvingwash/metal, source/developer/debug_drawing.jai:169], [@ivo-balbaert/the_way_to_jai, examples/33/33.2B_bouncing_square.jai:60]
make_vector4 :: (using v: Vector2, z: float, w: float) -> Vector4 {
    return .{ x, y, z, w };
}

// Extends a `Vector3` with a w component.
//
// - v: supplies x, y and z.
// - w: the w component.

// A `Vector4` with all components set to `x`, or one built from a `Vector3` and a `w`, or a `Vector2` and a `z` and `w`. To build one from four numbers, write `xyzw(x, y, z, w)` or `Vector4.{ x, y, z, w }`.
//
// ```jai
// assert(make_vector4(1) == xyzw(1, 1, 1, 1));
// assert(make_vector4(xyz(1, 2, 3), 1) == xyzw(1, 2, 3, 1));
// ```
// Sources: [@jblow-2017-08-04-slideshow-program-part-2-input-handling, 0:07:17], [@irvingwash/metal, source/developer/debug_drawing.jai:169], [@ivo-balbaert/the_way_to_jai, examples/33/33.2B_bouncing_square.jai:60]
make_vector4 :: (using v: Vector3, w: float) -> Vector4 {
    return .{ x, y, z, w };
}

// Extends a `Vector2` with z and w components.
//
// - v: supplies x and y.
// - z: the z component.
// - w: the w component.

// Builds a `Vector4` from four components, from one number for all four, from a `Vector3` and a `w`, or from a `Vector2` plus `z` and `w`.
//
// ```jai
// assert(xyzw(1, 2, 3, 4) == Vector4.{ 1, 2, 3, 4 });
// assert(xyzw(xy(1, 2), 3, 4) == xyzw(1, 2, 3, 4));
// ```
// Sources: [@kooparse/ui_builder, demo/demo.jai:652], [@kooparse/pixel_maker, demo/demo.jai:122], [@de-senk/pimp, examples/src/draw_commands.jai:824]
xyzw :: (using v: Vector2, z: float, w: float) -> Vector4 {
    return make_vector4(v, z, w);
}

// Extends a `Vector3` with a w component.
//
// - v: supplies x, y and z.
// - w: the w component.

// Builds a `Vector4` from four components, from one number for all four, from a `Vector3` and a `w`, or from a `Vector2` plus `z` and `w`.
//
// ```jai
// assert(xyzw(1, 2, 3, 4) == Vector4.{ 1, 2, 3, 4 });
// assert(xyzw(xy(1, 2), 3, 4) == xyzw(1, 2, 3, 4));
// ```
// Sources: [@kooparse/ui_builder, demo/demo.jai:652], [@kooparse/pixel_maker, demo/demo.jai:122], [@de-senk/pimp, examples/src/draw_commands.jai:824]
xyzw :: (using v: Vector3, w: float) -> Vector4 {
    return make_vector4(v, w);
}

// The same procedure as `cross_product`.
//
// ```jai
// assert(cross(xyz(0, 0, 1), xyz(1, 0, 0)) == xyz(0, 1, 0));
// ```
// Sources: [@jai-toolbox/math, module.jai:180], [@max3a3/sdl3_jacket_jai, src/sdl-examples/example_common.jai:460], [@colinbellino/sokol-jai, examples/math.jai:19]
cross :: cross_product;

// The cross product of `a` and `b`, perpendicular to both. Also available as `cross`.
//
// - a: the left vector.
// - b: the right vector.

// The cross product of two `Vector3`: perpendicular to both, with length `|a||b|sin(angle)`, and zero when they are parallel. Right-handed: `x` cross `y` is `z`. Also spelled `cross`.
//
// ```jai
// assert(cross(xyz(1, 0, 0), xyz(0, 1, 0)) == xyz(0, 0, 1));
// assert(cross(xyz(0, 1, 0), xyz(1, 0, 0)) == xyz(0, 0, -1));
// ```
// Sources: [@jai-toolbox/math, module.jai:515], [@jdiaz97/bombjai, src/gfx/camera3d.jai:16], [@carterhall/ender, main.jai:350]
cross_product :: (a: Vector3, b: Vector3) -> Vector3 {
    return .{ a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x };
} @UseResult

// Rotates `v` counterclockwise about the origin.
//
// - v: the vector to rotate.
// - theta: the angle in radians.

// Rotates a vector or a matrix.
//
// - `rotate(v: Vector2, theta)` turns the vector counter-clockwise by `theta` radians; a pointer rotates in place.
// - `rotate(v: Vector3, q)` applies a unit quaternion `q`; a pointer rotates in place.
// - `rotate(m: Matrix3 or Matrix4, q)` returns `m * rotation_matrix(q)`, so the rotation is applied before `m`'s own transform.
//
// ```jai
// v := rotate(xy(1, 0), PI / 2);
// assert(abs(v.x) < 0.0001 && abs(v.y - 1) < 0.0001);
//
// q: Quaternion;
// set_from_axis_and_angle(*q, xyz(0, 0, 1), PI);
// w := rotate(xyz(1, 0, 0), q);
// assert(abs(w.x + 1) < 0.0001 && abs(w.y) < 0.0001);
// ```
// Sources: [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 1:15:04], [@carterhall/ender, main.jai:241], [@ksnnacar/enet-jai, examples/render_to_texture.jai:183]
rotate :: (v: Vector2, theta: float) -> Vector2 {
    c := cos(theta);
    s := sin(theta);
    return .{ c * v.x - s * v.y, s * v.x + c * v.y };
}

// Rotates `*v` counterclockwise about the origin, in place.
//
// - v: the vector to rotate.
// - theta: the angle in radians.

// Rotates a vector or a matrix.
//
// - `rotate(v: Vector2, theta)` turns the vector counter-clockwise by `theta` radians; a pointer rotates in place.
// - `rotate(v: Vector3, q)` applies a unit quaternion `q`; a pointer rotates in place.
// - `rotate(m: Matrix3 or Matrix4, q)` returns `m * rotation_matrix(q)`, so the rotation is applied before `m`'s own transform.
//
// ```jai
// v := rotate(xy(1, 0), PI / 2);
// assert(abs(v.x) < 0.0001 && abs(v.y - 1) < 0.0001);
//
// q: Quaternion;
// set_from_axis_and_angle(*q, xyz(0, 0, 1), PI);
// w := rotate(xyz(1, 0, 0), q);
// assert(abs(w.x + 1) < 0.0001 && abs(w.y) < 0.0001);
// ```
// Sources: [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 1:15:04], [@carterhall/ender, main.jai:241], [@ksnnacar/enet-jai, examples/render_to_texture.jai:183]
rotate :: (v: *Vector2, theta: float) {
    v.* = rotate(v.*, theta);
}

#scope_module

dot :: dot_product;
MyVectors :: .[Vector2, Vector3, Vector4, Quaternion];

// Preserve range and significand precision until the final public binary32
// result. Normalization must not divide by that rounded/overflowed result.
length_wide :: (v: $T/MyVectors) -> float64 {
    largest: float64 = 0;

    for x: v.component {
        if isnan(x) return FLOAT64_NAN;
        largest = max(largest, abs(cast(float64) x));
    }

    if largest == 0 || isinf(largest) return largest;

    sum: float64 = 0;

    for x: v.component {
        scaled := cast(float64) x / largest;
        sum += scaled * scaled;
    }

    return largest * sqrt(sum);
}

unit_vector_wide :: (v: $T/MyVectors) -> T {
    wide := length_wide(v);
    if wide == 0 return v;

    r := v;
    for *x: r.component x.* = cast(float) (cast(float64) x.* / wide);

    return r;
}
