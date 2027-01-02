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

The [API reference](https://jacket.matteopolak.com) lists every procedure, and each has an example. Use [Geometry](geometry.md) for intersections and culling on top of these types.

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

`m * v` transforms `v` and `a * b` applies `b` first, so a camera is `projection * view * model`. `m.cols[3]` holds a `Mat4`'s translation and `m.e` is the 16 floats in the order a GPU buffer expects. Angles are radians, with `radians` and `degrees` to convert. Procedures that make a value take its type first, as in `rotation_z(DQuat, a)` and `translation(Affine3, v)`. Element types never mix, `Vec3 + IVec3` and `Vec3 == Vec3A` failing to compile with a message naming `convert`, and an untyped literal beside a value takes its type (`v == .{0, 0, 1}`). Beside a matrix or quaternion it's a vector of the right size, as in `m * .{1, 2, 3, 1}`, `q * .{0, 0, 1}` and `transform_point(m, .{1, 1, 1})`.

Vectors have `ZERO`, `ONE`, `MIN`, `MAX` and the axes `X Y Z W`, signed ones also `NEG_ONE` and `NEG_X` to `NEG_W`, `BVec` has `TRUE` and `FALSE`, and matrices, quaternions and affine transforms have `IDENTITY` (matrices `ZERO` too). `convert(To, value)` changes the element type (truncating floats toward zero), moves between `Vec3` and `Vec3A`, `Mat3` and `Mat3A` or `Affine3` and `Affine3A`, keeps the top-left corner of a larger matrix, turns a `Quat` into a `Vec4` and an `Affine3` into a `Mat4` and back. `extend(v, w)` adds an element, `truncate(v)` drops the last, `swizzle(v, "zyx")` picks 2 to 4 by letter (`xyzw` or `rgba`, a letter past the end not compiling) and `splat(Vec3, 2)` repeats one value.

## Scalar math

The module has the scalar functions and constants games need, such as `PI`, `TAU`, the trigonometry, `floor`, `clamp` and `mix(a, b, t)`, so you don't have to import `Math` as well, and importing it too causes no ambiguity. `abs` of an unsigned integer doesn't compile, and a bare literal given to `abs` is a `float32`, so type it (`abs(cast(s32) -3)`).

## Vectors

`+ - * /` work elementwise and with a scalar on either side, alongside unary `-`, `==`, `v[i]` and, for integers, `%`. Most geometry is what you'd expect from GLSL: `dot`, `cross`, `length`, `distance`, `normalize` (and `normalize_or_zero`), `project`, `reflect`, `refract`, `angle_between`, `slerp` and `rotate_towards`, with `perp`, `perp_dot` and `rotate` in 2D. The comparisons `less`, `greater`, `equal` and friends return a `BVec` for `all`, `any` and `select`.

`move_towards(current, target, max_distance)` steps toward the target without passing it. Interpolation is called `mix`, as in GLSL, so it doesn't clash with `Math`'s `lerp`.

## Matrices and quaternions

Build a matrix from its parts (`from_cols`, `from_rows`, `diagonal`) or from a transform (`translation`, `scale`, `rotation_x`, `from_axis_angle`, `from_quat`, `from_euler`, `from_scale_rotation_translation`). `transform_point` applies the translation, `transform_vector` doesn't and `project_point` divides by `w`. `to_scale_rotation_translation` takes a transform apart again. `inverse(m)` returns the inverse and `ok`, and a matrix with no inverse gives `ZERO` and false.

For quaternions, `q * r` composes and `q * v` rotates. `from_rotation_arc` turns one direction into another, and `slerp`, `nlerp` and `rotate_towards` interpolate the shorter way round.

`Euler_Order` names intrinsic rotation axes: `.YXZ` with angles `a, b, c` is `rotation_y(a) * rotation_x(b) * rotation_z(c)`, which is yaw, pitch, roll with Y up. At gimbal lock `to_euler` puts the whole turn in the first angle.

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

`normalize` can differ from `Math`'s in the last bit, so compare results with `approx_equal`. `scale(Mat3, 2.0)` doesn't compile because a `Mat3` can hold a 3D scale or a 2D transform, so say `scale(Mat3, Vec2.{ 2, 2 })` or `scale(Mat3, Vec3.{ 2, 2, 2 })`.

## Credits

The types, names and conventions follow [glam](https://github.com/bitshifter/glam-rs) (MIT OR Apache-2.0), and the tests are translated from glam's. The licence texts are `LICENSE-glam-MIT` and `LICENSE-glam-APACHE` in `stdlib/Extensions/Linear/`. See [Third-party material](../third-party.md).
