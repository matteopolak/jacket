# Linear

`Extensions/Linear` has vectors, matrices, quaternions and affine transforms for games and graphics, following the design of Rust's glam: column vectors, column-major storage, radians and right-handed defaults. Every type is generic over size and element, so one set of procedures covers `float32`, `float64` and integer forms.

```jai
#import "Basic";
#import "Extensions/Linear";

main :: () {
    view := look_at_rh(Mat4, Vec3.{ 0, 0, 5 }, Vec3.ZERO, Vec3.Y);
    projection := perspective_rh_zo(Mat4, radians(60.0), 16.0 / 9.0, 0.1, 100);
    model := from_scale_rotation_translation(Mat4, Vec3.ONE, rotation_y(Quat, 0.5), Vec3.{ 1, 0, 0 });
    clip := projection * view * model;
    print("%\n", project_point(clip, Vec3.ZERO));

    v := Vec3.{ 3, 4, 0 };
    print("% % %\n", length(v), normalize(v), swizzle(v, "yx"));
}
```

```text
{0.194856, 0, 0.980981}
5 {0.6, 0.8, 0} {4, 3}
```

The module's header in `stdlib/Extensions/Linear/module.jai` is a longer tutorial and every procedure has a doc comment with an example.

## Types

| Type | What it is |
| --- | --- |
| `Vec(N, T)` | 2 to 4 elements named `x y z w`, also the array `e` |
| `Vec2`, `Vec3`, `Vec4` | `float32`; `Vec3` is 12 bytes |
| `Vec3A` | a `Vec3` padded and aligned to 16 bytes, for SIMD and GPU uniform buffers |
| `DVec`, `IVec`, `UVec`, `BVec` 2 to 4 | `float64`, `s32`, `u32` and `bool`, the last being comparison results |
| `Mat(N, T)`, `Mat2`, `Mat3`, `Mat4`, `DMat2` to `4` | square, stored as `N` columns in `cols`, elements also in `e` |
| `Quat`, `DQuat` | rotation quaternions |
| `Mat3A` | a `Mat3` of `Vec3A` columns, 48 bytes and 16-aligned, with no flat `e` |
| `Affine2`, `Affine3`, `DAffine` | a `basis` matrix and `origin` vector, a transform without the projective row |
| `Affine3A` | an `Affine3` with a `Mat3A` basis and `Vec3A` origin, 64 bytes, 16-aligned |

A new `Mat`, `Quat` or `Affine` is the identity and a vector is zero.

## Conventions

`m * v` transforms `v` and `a * b` applies `b` first, so a camera is `projection * view * model`. `m.cols[3]` holds a `Mat4`'s translation and `m.e` is the 16 floats in the order a GPU buffer expects. Angles are radians, with `radians` and `degrees` to convert. Procedures that make a value take its type first, as in `rotation_z(DQuat, a)` and `translation(Affine3, v)`. Element types never mix, `Vec3 + IVec3` and `Vec3 == Vec3A` failing to compile with a message naming `convert`, and an untyped literal beside a value takes its type (`v == .{0, 0, 1}`); beside a matrix or quaternion it's a vector of the right size, as in `m * .{1, 2, 3, 1}`, `q * .{0, 0, 1}` and `transform_point(m, .{1, 1, 1})`.

Vectors have `ZERO`, `ONE`, `MIN`, `MAX` and the axes `X Y Z W`, signed ones also `NEG_ONE` and `NEG_X` to `NEG_W`, `BVec` has `TRUE` and `FALSE`, and matrices, quaternions and affine transforms have `IDENTITY` (matrices `ZERO` too). `convert(To, value)` changes the element type (truncating floats toward zero), moves between `Vec3` and `Vec3A`, `Mat3` and `Mat3A` or `Affine3` and `Affine3A`, keeps the top-left corner of a larger matrix, turns a `Quat` into a `Vec4` and an `Affine3` into a `Mat4` and back. `extend(v, w)` adds an element, `truncate(v)` drops the last, `swizzle(v, "zyx")` picks 2 to 4 by letter (`xyzw` or `rgba`, a letter past the end not compiling) and `splat(Vec3, 2)` repeats one value.

## Scalar math

Linear has the scalar functions and constants games need, so it stands alone: `PI`, `TAU` (exactly `2 * PI`), `HALF_PI`, `EPSILON` and `FLOAT_MAX` as `float32` with `DPI` and friends as `float64`, `sin cos tan asin acos atan atan2`, `sqrt exp log pow`, `floor ceil round trunc fract`, `abs sign min max clamp`, and `mix(a, b, t)` and `recip` for floats. They return their argument's type, `abs`, `floor` and the others also take vectors, `is_nan` tests a float and `round` takes halves away from zero. A program that imports `Math` or `Basic` too calls them unqualified, since `PI`, `TAU`, the trigonometry, roots, `floor`, `ceil` and `abs` are the declarations `Math` exports, `min max clamp` are `Basic`'s and `round` and `trunc` are compiler intrinsics. `abs` of an unsigned integer doesn't compile, and a bare literal given to `abs` is a `float32`, so type it (`abs(cast(s32) -3)`).

## Vectors

`+ - * /` work elementwise and with a scalar on either side, `%` on integer vectors, with unary `-`, `==` and `v[i]`.

- Geometry: `dot cross length length_squared distance distance_squared normalize normalize_or normalize_or_zero is_normalized clamp_length angle_between project reject reflect refract any_perpendicular any_orthonormal_pair project_normalized reject_normalized slerp rotate_towards`, and in 2D `perp perp_dot signed_angle from_angle to_angle rotate`.
- Elementwise: `min max clamp abs sign floor ceil round trunc fract recip mix midpoint move_towards sqrt exp log pow sin cos rem_euclid div_euclid`.
- Positions and reductions: `min_position max_position` give the index of the smallest or largest element, and `min_element max_element element_sum element_product` reduce.
- Comparisons: `less less_eq greater greater_eq equal not_equal` return a `BVec`, which `all`, `any` and `select` use, and `is_finite is_nan approx_equal` check.

`midpoint(a, b)` is halfway between two points, `move_towards(current, target, max_distance)` steps toward the target without passing it, `mix` is named as in GLSL so it doesn't compete with `Math`'s generic `lerp`, and `fract(v)` is `v - floor(v)`.

## Matrices and quaternions

Matrices are built with `from_cols`, `from_rows`, `diagonal`, `translation`, `scale` (a vector, or one number for a `Mat4` or `Affine`), `rotation_x/y/z`, `rotation` (2D), `from_axis_angle`, `from_quat`, `from_euler`, `from_scale_rotation_translation`, `from_rotation_translation` and, in 2D, `from_scale_angle_translation` (`Mat3`, `Affine2`) and `from_scale_angle` (`Mat2`). `row`, `transpose`, `determinant`, `inverse`, `to_euler`, `to_scale_rotation_translation` and `to_scale_angle_translation` read them, and `transform_point` applies the translation, `transform_vector` doesn't and `project_point` divides by `w`. `inverse(m)` returns the inverse and `ok`, a zero determinant or a result that isn't finite giving `ZERO` and false.

`Quat * Quat` composes and `Quat * Vec3` rotates, with `rotation_x/y/z`, `from_axis_angle`, `from_euler`, `from_mat`, `from_rotation_arc`, `from_rotation_arc_2d`, `from_scaled_axis`, `to_scaled_axis`, `to_axis_angle`, `to_euler`, `conjugate`, `inverse`, `normalize`, `normalize_or`, `dot`, `length`, `angle_between`, `is_near_identity`, `rotate_towards`, `slerp` and `nlerp`, the last three taking the shorter way round.

`Euler_Order` names intrinsic rotation axes, `.YXZ` with angles `a, b, c` being `rotation_y(a) * rotation_x(b) * rotation_z(c)`, the yaw, pitch, roll order for Y up. `to_euler` reads them back and at gimbal lock puts the whole turn in the first.

## Cameras and projections

| Procedure | Depth range | For |
| --- | --- | --- |
| `perspective_rh_zo`, `_lh_zo` | 0 to 1 | WebGPU, Vulkan, Metal, Direct3D |
| `perspective_rh_no`, `_lh_no` | -1 to 1 | OpenGL |
| `perspective_infinite_reverse_rh_zo`, `_lh_zo` | 1 near, 0 at infinity | reverse-Z depth buffers |
| `perspective_infinite_rh_zo`, `_lh_zo` | 0 near, 1 at infinity | a far plane at infinity |
| `frustum_rh_zo`, `_lh_zo`, `_rh_no`, `_lh_no` | as above | off-center projections from the near plane's edges |
| `orthographic_rh_zo`, `_lh_zo`, `_rh_no`, `_lh_no` | as above | 2D and shadow maps |

`look_at_rh`, `look_at_lh`, `look_to_rh` and `look_to_lh` make a view as a `Mat4` or `Affine3`, or as a `Mat3` or `Quat` for the rotation alone, `look_to_rh(Quat, direction, up)` taking no eye. None flips Y, so scale Y by -1 for Vulkan's Y-down clip space.

## Things to watch

`normalize` multiplies by a `float32` reciprocal of the length, as glam does, while `Math` divides each element in `float64`, so results can differ in the last bit and are compared with `approx_equal`. `scale(Mat3, 2.0)` doesn't compile because a `Mat3` can be a 3D scale or a 2D transform, so say `scale(Mat3, Vec2.{ 2, 2 })` or `scale(Mat3, Vec3.{ 2, 2, 2 })`. The code is scalar, the `SIMD` module having shown no gain for operations of 3 and 4 elements.

## Credits

The types, names and conventions follow [glam](https://github.com/bitshifter/glam-rs) (MIT OR Apache-2.0), with the license texts `LICENSE-glam-MIT` and `LICENSE-glam-APACHE` in `stdlib/Extensions/Linear/`, and the tests in `vectors.jai`, `matrices.jai`, `quaternions.jai`, `affine.jai`, `cameras.jai` and `euler.jai` are translated from glam's. See [Third-party material](../third-party.md).
