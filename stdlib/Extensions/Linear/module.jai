// Vectors, matrices, quaternions and affine transforms for games and graphics: positions,
// directions, colors, cameras and object placement. Every type is a plain value with no owned
// memory, and every operation gives the same result in the interpreter and in compiled code.
//
// ## The types
//
// - [Vec] `(N, T)`: 2 to 4 elements. `Vec2 Vec3 Vec4` hold `float32`, `DVec*` `float64`, `IVec*`
//   `s32`, `UVec*` `u32`, and `BVec*` are `bool` masks from comparisons. Fields are `x y z w`;
//   `v[i]` and `v.e` index them.
// - [Vec3A]: a `Vec3` padded to 16 bytes and 16-aligned, for SIMD and GPU uniform buffers.
// - [Mat] `(N, T)`: square matrices `Mat2 Mat3 Mat4` (and `DMat*`), stored as columns.
// - [Quat] and [DQuat]: unit quaternions for rotations.
// - [Affine2] and [Affine3]: a linear part plus a translation, a compact stand-in for a transform
//   matrix.
// - [Mat3A] and [Affine3A]: the 16-aligned forms of `Mat3` and `Affine3`, built on [Vec3A].
//
// The API follows Rust's glam (MIT OR Apache-2.0); tests translated from glam's are marked in
// `tests/` with its license.
//
// Literals build values: `Vec3.{1, 2, 3}`. Each type has constants such as `Vec3.ZERO`, `Vec3.ONE`,
// `Vec3.X`, `Vec3.NEG_Z`, `Mat4.IDENTITY` and `Quat.IDENTITY`. A new `Mat4`, `Quat` or `Affine3`
// is the identity. An untyped literal beside a value takes its type: `v == .{0, 0, 1}`, and beside a
// matrix or quaternion it is a vector of the right size: `m * .{1, 2, 3}`. Procedures that
// build a value take its type first, which is also how a `float64` version is asked for:
// `rotation_z(Mat3, a)`, `rotation_z(DQuat, a)`.
//
// ## Conventions
//
// - Right-handed coordinates by default, Y up. Camera and projection procedures name their
//   handedness and depth range: `perspective_rh_zo` (depth 0..1, for WebGPU, Vulkan, Metal and
//   Direct3D), `perspective_rh_no` (depth -1..1, for OpenGL), and `_lh_` forms.
// - Column vectors: `m * v` transforms `v`, and `a * b` applies `b` first. A camera's matrix is
//   `projection * view * model`.
// - Column-major storage: `m.cols[3]` is a transform's translation and `m.e` is the 16 floats in
//   the order a GPU buffer expects.
// - Angles are radians. [radians] converts from degrees. Positive angles turn counterclockwise
//   when you look down the axis toward the origin.
// - Element types never mix: `Vec3 + IVec3` does not compile, and the error names the fix,
//   [convert]: `convert(Vec3, iv)`. The same goes for Vec3 and Vec3A, and Quat and DQuat.
//
// ## Scalar math
//
// `#import "Extensions/Linear"` is enough for game math, with no `Math` beside it:
//
// - Constants: [PI], [TAU], [HALF_PI], [EPSILON] and [FLOAT_MAX] are `float32`; `DPI`, `DTAU`,
//   `DHALF_PI`, `DEPSILON` and `DFLOAT_MAX` are `float64`.
// - Functions of a `float32` or `float64`: [sin] [cos] [tan] [asin] [acos] [atan] [atan2] [sqrt] [exp]
//   [log] [pow] [floor] [ceil] [round] [trunc] [fract] [abs].
// - Of any number, integers too, giving the argument's own type: [abs] (signed types only; an
//   unsigned argument is a compile error), [sign], [min], [max] and [clamp]. A bare integer
//   literal given to `abs` is a `float32`; type it (`abs(cast(s32) -3)`).
// - Of floats: [mix] (`mix(a, b, t)`) and [recip].
//
// The same names also work on vectors (`abs(v)`, `floor(v)`, `min(a, b)`). A program that imports
// `Math` or `Basic` too can call them unqualified: the names they share are the same declarations,
// so a call finds one candidate whichever module is imported first.
//
// ```jai
// // A point on a circle of radius 2, a quarter of the way round.
// angle := TAU / 4;
// point := Vec2.{ 2 * cos(angle), 2 * sin(angle) };
// assert(approx_equal(point, Vec2.{ 0, 2 }, 1.0e-6) && clamp(point.y, 0, 1) == 1);
// ```
//
// ## A worked example
//
// ```jai
// // A camera at (0, 0, 5) looking at the origin, with a 60-degree vertical field of view.
// view := look_at_rh(Mat4, Vec3.{ 0, 0, 5 }, Vec3.ZERO, Vec3.Y);
// proj := perspective_rh_zo(Mat4, radians(cast(float) 60.0), 16.0 / 9.0, 0.1, 100);
// view_proj := proj * view; // view first, then the projection
//
// // The origin is straight ahead, so it lands in the middle of the screen.
// ndc := project_point(view_proj, Vec3.ZERO);
// assert(approx_equal(swizzle(ndc, "xy"), Vec2.ZERO, 1.0e-6) && ndc.z > 0 && ndc.z < 1);
//
// // Place a model: scale by 2, turn 90 degrees about +Y, then move up by 1.
// turn := from_axis_angle(Quat, Vec3.Y, radians(cast(float) 90.0));
// model := from_scale_rotation_translation(Mat4, Vec3.{ 2, 2, 2 }, turn, Vec3.{ 0, 1, 0 });
//
// // A point gets all three; a direction ignores the move.
// assert(approx_equal(transform_point(model, Vec3.X), Vec3.{ 0, 1, -2 }, 1.0e-5));
// assert(approx_equal(transform_vector(model, Vec3.X), Vec3.{ 0, 0, -2 }, 1.0e-5));
//
// // Quaternions rotate vectors directly and blend smoothly.
// assert(approx_equal(turn * Vec3.X, Vec3.NEG_Z, 1.0e-6));
// halfway := slerp(Quat.IDENTITY, turn, 0.5);
// assert(approx_equal(angle_between(Quat.IDENTITY, halfway), radians(cast(float) 45.0), 1.0e-5));
//
// // Vectors interpolate with mix; directions are normalized before use.
// position := mix(Vec3.ZERO, Vec3.{ 10, 0, 0 }, 0.25);
// heading := normalize(Vec3.{ 3, 0, 4 });
// assert(position == Vec3.{ 2.5, 0, 0 } && approx_equal(length(heading), 1, 1.0e-6));
// ```
//
// ## Common pitfalls
//
// - Vec3 or Vec3A: use `Vec3` (12 bytes) for vertex data and arrays you upload as they are, and
//   `Vec3A` where a GPU buffer lays out a `vec3` in 16 bytes. They do not mix without [convert].
// - Point or vector: [transform_point] applies translation, [transform_vector] does not. Normals
//   under non-uniform scale need `transpose(inverse(m))`.
// - Projections: [transform_point] skips the divide by `w`; use [project_point] for a
//   projection matrix.
// - Zero-length vectors: [normalize] of a zero vector gives NaN. Use [normalize_or_zero] or
//   [normalize_or] when a vector can be zero, such as input direction or velocity.
// - Order: `a * b` applies `b` first, for matrices, quaternions and affine transforms alike.
// - Rounding: [normalize] multiplies by a `float32` reciprocal of the length, as glam does, where
//   `Math` divides each element in `float64`. The two can differ in the last bit, so compare with
//   [approx_equal] and not `==` when a result came from both.
// - Inverses: [inverse] of a matrix returns `(result, ok)`; a singular matrix gives `ok = false`.
//
// ## More
//
// Swizzles are [swizzle] (`swizzle(v, "zyx")`, checked at compile time). Componentwise
// comparisons such as [less] give a `BVec`, reduced by [all] and [any] or used by [select]. The
// guide in `docs/extensions/linear.md` lists every procedure by topic.
//
// Credits: the types, names and conventions follow the glam crate (MIT OR Apache-2.0,
// https://github.com/bitshifter/glam-rs). Its license texts, from commit
// 26f184cbb7e6e71c35c624aad1eeb5e33d6ac88d, are `LICENSE-glam-MIT` and `LICENSE-glam-APACHE` in
// this folder. The tests `vectors.jai`, `matrices.jai`, `quaternions.jai`, `affine.jai`, `cameras.jai`
// and `euler.jai` are translated from glam's tests.

// test: timeout(120)

// ---- Types ----

// `N` elements of `T` (2, 3 or 4), named `x`, `y`, `z`, `w` up to N and also reachable as the array
// `e`, so `v.z` on a 2-element vector does not compile. `T` is a number type or `bool`. The short
// names below cover the common cases. `PADDED` makes a 3-element vector 16 bytes and 16-aligned
// (see [Vec3A]).
//
// A vector whose four 4-byte lanes fill 16 bytes (`Vec4`, `IVec4`, `UVec4`, `Vec3A`) is 16-byte
// aligned, so it loads into one SIMD register and matches a GPU `vec4`. Every other vector is packed:
// a `Vec3` is 12 bytes, ready for vertex buffers.
//
// ```jai
// v := Vec3.{ 1, 2, 3 };
// v.z += 1;
// v[0] = 5; // the same as v.x = 5
// assert(v.e[2] == 4 && v == Vec3.{ 5, 2, 4 });
// assert(size_of(Vec3) == 12 && size_of(Vec3A) == 16 && align_of(Vec4) == 16);
// ```
Vec :: struct(N: int, T: Type, PADDED := false) #modify {
    return vector_parameters_valid(N, T, PADDED);
} {
    x: T #align #run lane_alignment(N, T, PADDED);
    y: T;
    #if N >= 3 z: T;
    #if N >= 4 w: T;
    #overlay(x) e: [N] T;

    #if T == bool {
        FALSE :: Vec(N, T, PADDED).{};
        TRUE :: #run splat(Vec(N, T, PADDED), true);
    } else {
        ZERO :: Vec(N, T, PADDED).{};
        ONE :: #run splat(Vec(N, T, PADDED), 1);
        MIN :: #run splat(Vec(N, T, PADDED), lowest_value(T));
        MAX :: #run splat(Vec(N, T, PADDED), highest_value(T));
        X :: #run axis(Vec(N, T, PADDED), 0, 1);
        Y :: #run axis(Vec(N, T, PADDED), 1, 1);
        #if N >= 3 Z :: #run axis(Vec(N, T, PADDED), 2, 1);
        #if N >= 4 W :: #run axis(Vec(N, T, PADDED), 3, 1);

        #if #run type_is_signed(T) {
            NEG_ONE :: #run splat(Vec(N, T, PADDED), -1);
            NEG_X :: #run axis(Vec(N, T, PADDED), 0, -1);
            NEG_Y :: #run axis(Vec(N, T, PADDED), 1, -1);

            #if N >= 3 NEG_Z :: #run axis(Vec(N, T, PADDED), 2, -1);
            #if N >= 4 NEG_W :: #run axis(Vec(N, T, PADDED), 3, -1);
        }
    }
}

// `float32` vectors: positions, directions, colors, texture coordinates.
Vec2 :: Vec(2, float32);
// A `Vec` of 3 `float32` elements.
Vec3 :: Vec(3, float32);
// A `Vec` of 4 `float32` elements.
Vec4 :: Vec(4, float32);

// A `Vec3` stored in 16 bytes with 16-byte alignment, the fourth lane unused. It matches a GPU
// `vec3` in a uniform or storage buffer and loads into one SIMD register. It is a type of its own:
// `convert(Vec3, a)` and `convert(Vec3A, v)` move between the two.
//
// ```jai
// a := Vec3A.{ 1, 2, 3 };
// v := convert(Vec3, a);
// assert(v == Vec3.{ 1, 2, 3 } && size_of(Vec3A) == 16);
// ```
Vec3A :: Vec(3, float32, true);

// `float64` vectors, for large worlds and precise accumulation.
DVec2 :: Vec(2, float64);
// A `Vec` of 3 `float64` elements.
DVec3 :: Vec(3, float64);
// A `Vec` of 4 `float64` elements.
DVec4 :: Vec(4, float64);

// `s32` vectors: grid cells, pixel coordinates.
IVec2 :: Vec(2, s32);
// A `Vec` of 3 `s32` elements.
IVec3 :: Vec(3, s32);
// A `Vec` of 4 `s32` elements.
IVec4 :: Vec(4, s32);

// `u32` vectors: sizes, indices.
UVec2 :: Vec(2, u32);
// A `Vec` of 3 `u32` elements.
UVec3 :: Vec(3, u32);
// A `Vec` of 4 `u32` elements.
UVec4 :: Vec(4, u32);

// Masks, one `bool` per element, from the comparisons such as [less]; reduce them with [all] and
// [any] or pick elements with [select].
BVec2 :: Vec(2, bool);
// A mask of 3 `bool` elements.
BVec3 :: Vec(3, bool);
// A mask of 4 `bool` elements.
BVec4 :: Vec(4, bool);

// An `N`-by-`N` matrix of floats, stored as `N` column vectors (column-major) and multiplied with
// column vectors: `m * v` transforms `v`, and `a * b` applies `b` first. A new matrix is the
// identity. `m.cols[3]` is a 4x4 transform's translation column; `m.e` is the 16 floats in the
// order a GPU expects. `m[c]` is column `c`, so `m[c][r]` is row `r` of column `c`.
//
// `PADDED` makes a 3x3 `float32` matrix of [Vec3A] columns, 48 bytes and 16-aligned: see [Mat3A].
// It has no flat `e` array, because every column has a spare lane.
//
// ```jai
// m: Mat4;
// assert(m == Mat4.IDENTITY);
// m = translation(Mat4, Vec3.{ 1, 2, 3 });
// assert(m.cols[3] == Vec4.{ 1, 2, 3, 1 } && m.e[12] == 1 && m[3][1] == 2);
// ```
Mat :: struct(N: int, T: Type, PADDED := false) #modify {
    if N < 2 || N > 4 return false, tprint("Linear: a Mat is 2x2, 3x3 or 4x4, not %x%", N, N);
    if PADDED && (N != 3 || (cast(*Type_Info) T).runtime_size != 4) return false, tprint("Linear: only a 3x3 matrix of 4-byte elements can be PADDED, not Mat(%, %)", N, T);
    return float_parameter_valid("Mat", T);
} {
    cols: [N] Vec(N, T, PADDED) = #run identity_columns(N, T, PADDED);
    #if !PADDED #overlay(cols) e: [N * N] T;

    IDENTITY :: Mat(N, T, PADDED).{};
    ZERO :: Mat(N, T, PADDED).{ cols = #run zero_columns(N, T, PADDED) };
}

// A 2 by 2 `Mat` of `float32` elements.
Mat2 :: Mat(2, float32);
// A 3 by 3 `Mat` of `float32` elements.
Mat3 :: Mat(3, float32);
// A 4 by 4 `Mat` of `float32` elements.
Mat4 :: Mat(4, float32);
// A 2 by 2 `Mat` of `float64` elements.
DMat2 :: Mat(2, float64);
// A 3 by 3 `Mat` of `float64` elements.
DMat3 :: Mat(3, float64);
// A 4 by 4 `Mat` of `float64` elements.
DMat4 :: Mat(4, float64);

// A `Mat3` whose columns are [Vec3A]: 48 bytes and 16-aligned, matching a GPU `mat3x3` in a uniform
// or storage buffer and holding a column per SIMD register. It is a type of its own;
// `convert(Mat3, m)` and `convert(Mat3A, m)` move between the two. It has the same operations as
// `Mat3`, multiplies a `Vec3` or a `Vec3A`, and is built from `Vec3` values (`from_cols` takes
// `Vec3A` columns).
//
// ```jai
// m := rotation_z(Mat3A, 1.5707964);
// assert(approx_equal(m * Vec3.X, Vec3.Y, 1.0e-6) && size_of(Mat3A) == 48 && align_of(Mat3A) == 16);
// assert(convert(Mat3, m) == rotation_z(Mat3, 1.5707964));
// ```
Mat3A :: Mat(3, float32, true);

// A rotation as a unit quaternion `x*i + y*j + z*k + w`, in the `x, y, z, w` order glTF uses. A new
// quaternion is the identity (no rotation). `q * v` rotates the vector `v`, and `a * b` rotates by
// `b` first, then `a`. Use the aliases [Quat] (`float32`, 16-byte aligned) and [DQuat] (`float64`).
//
// ```jai
// q: Quat;
// assert(q == Quat.IDENTITY && q.w == 1);
// ```
Quat_Of :: struct(T: Type) #modify {
    return float_parameter_valid("Quat_Of", T);
} {
    x: T #align #run lane_alignment(4, T, false);
    y: T;
    z: T;
    w: T = 1;
    #overlay(x) e: [4] T;

    IDENTITY :: Quat_Of(T).{};
}

// A `Quat_Of` `float32` elements.
Quat :: Quat_Of(float32);
// A `Quat_Of` `float64` elements.
DQuat :: Quat_Of(float64);

// A `D`-dimensional affine transform (2 or 3): a linear part `basis` (rotation, scale, shear) and a
// translation `origin`. It does what a 4x4 (or 3x3) transform matrix with a `0 0 0 1` bottom row
// does, in less space and fewer operations. A point maps to `basis * p + origin`. A new one is
// the identity. Convert to a matrix for the GPU with `convert(Mat4, a)`.
//
// ```jai
// a := translation(Affine3, Vec3.{ 0, 1, 0 }) * scale(Affine3, Vec3.{ 2, 2, 2 });
// assert(transform_point(a, Vec3.{ 1, 0, 0 }) == Vec3.{ 2, 1, 0 });
// assert(transform_vector(a, Vec3.{ 1, 0, 0 }) == Vec3.{ 2, 0, 0 });
// ```
Affine :: struct(D: int, T: Type, PADDED := false) #modify {
    if D != 2 && D != 3 return false, tprint("Linear: an Affine is 2- or 3-dimensional, not %", D);
    if PADDED && (D != 3 || (cast(*Type_Info) T).runtime_size != 4) return false, tprint("Linear: only a 3D affine transform of 4-byte elements can be PADDED, not Affine(%, %)", D, T);
    return float_parameter_valid("Affine", T);
} {
    basis: Mat(D, T, PADDED);
    origin: Vec(D, T, PADDED);

    IDENTITY :: Affine(D, T, PADDED).{};
}

// An `Affine` transform in 2D with `float32` elements.
Affine2 :: Affine(2, float32);
// An `Affine` transform in 3D with `float32` elements.
Affine3 :: Affine(3, float32);
// An `Affine` transform in 2D with `float64` elements.
DAffine2 :: Affine(2, float64);
// An `Affine` transform in 3D with `float64` elements.
DAffine3 :: Affine(3, float64);

// An `Affine3` with a [Mat3A] basis and a [Vec3A] origin: 64 bytes and 16-aligned, so a transform
// is four SIMD registers. It has the same operations as `Affine3` and takes and gives `Vec3` or
// `Vec3A` points; `convert(Affine3, a)` and `convert(Affine3A, a)` move between the two.
//
// ```jai
// a := translation(Affine3A, Vec3.{ 1, 2, 3 }) * scale(Affine3A, Vec3.{ 2, 2, 2 });
// assert(transform_point(a, Vec3.X) == Vec3.{ 3, 2, 3 } && size_of(Affine3A) == 64);
// assert(transform_point(a, Vec3A.X) == Vec3A.{ 3, 2, 3 });
// ```
Affine3A :: Affine(3, float32, true);

// The order of the three rotations in [from_euler] and [to_euler], read left to right: `.YXZ` turns
// about Y by the first angle, then about the turned X by the second, then about the twice-turned Z
// by the third. As a product that is `rotation_y(a) * rotation_x(b) * rotation_z(c)`. `.YXZ` is the
// usual yaw, pitch, roll for a Y-up world.
Euler_Order :: enum u8 {
    XYZ;
    XZY;
    YXZ;
    YZX;
    ZXY;
    ZYX;
}

#load "support.jai";
#load "scalar.jai";
#load "vector.jai";
#load "matrix.jai";
#load "quaternion.jai";
#load "affine.jai";
#load "camera.jai";
