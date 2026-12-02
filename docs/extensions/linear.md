# Linear

`#import "Extensions/Linear"` provides vectors, matrices, quaternions and affine transforms for games and graphics. It follows the design of Rust's glam (MIT OR Apache-2.0): column vectors, column-major storage, radians and right-handed defaults. Every type is generic over its size and element type, so one set of procedures covers `float32`, `float64` and integer forms.

```jai
#import "Extensions/Linear";

view := look_at_rh(Mat4, Vec3.{0, 0, 5}, Vec3.ZERO, Vec3.Y);
proj := perspective_rh_zo(Mat4, radians(60.0), 16.0 / 9.0, 0.1, 100);
model := from_scale_rotation_translation(Mat4, Vec3.ONE, rotation_y(Quat, 0.5), Vec3.{1, 0, 0});
clip := proj * view * model;
ndc := project_point(clip, Vec3.ZERO);
```

The module header in `stdlib/Extensions/Linear/module.jai` is a longer tutorial, and every procedure has a doc comment with a runnable example.

## Types

| Type | What it is |
| --- | --- |
| `Vec(N, T)` | `N` elements (2 to 4) of `T`, named `x y z w`, also reachable as the array `e` |
| `Vec2 Vec3 Vec4` | `float32` vectors; `Vec3` is 12 bytes |
| `Vec3A` | a `Vec3` padded to 16 bytes and 16-aligned, for SIMD and GPU uniform buffers |
| `DVec2 DVec3 DVec4` | `float64` vectors |
| `IVec2..4`, `UVec2..4` | `s32` and `u32` vectors |
| `BVec2..4` | `bool` vectors, the results of comparisons |
| `Mat(N, T)`, `Mat2 Mat3 Mat4`, `DMat2..4` | square matrices stored as `N` columns, `cols`, with the elements in `e` |
| `Quat`, `DQuat` | rotation quaternions `x y z w` |
| `Mat3A` | a `Mat3` of `Vec3A` columns: 48 bytes, 16-aligned, with no flat `e` array |
| `Affine2 Affine3`, `DAffine2 DAffine3` | a matrix `basis` and a vector `origin`: a transform without the projective row |
| `Affine3A` | an `Affine3` with a `Mat3A` basis and a `Vec3A` origin: 64 bytes, 16-aligned |

A new `Mat`, `Quat` or `Affine` is the identity. Vectors start at zero.

## Conventions

- `m * v` transforms `v`, and `a * b` applies `b` first: a camera is `projection * view * model`.
- `m.cols[3]` holds a `Mat4`'s translation, and `m.e` is the 16 floats in the order a GPU buffer expects.
- Angles are radians. `radians` and `degrees` convert.
- Procedures that make a value take its type first: `rotation_z(Mat3, a)`, `rotation_z(DQuat, a)`, `translation(Affine3, v)`.
- Element types never mix. `Vec3 + IVec3` and `Vec3 == Vec3A` fail to compile with a message that names `convert`.
- An untyped literal beside a value takes its type: `v == .{0, 0, 1}`, `v + .{1, 1, 1}`. Beside a matrix or quaternion it is a vector of the right size and element type: `m * .{1, 2, 3, 1}`, `q * .{0, 0, 1}`, `transform_point(m, .{1, 1, 1})`.

## Constants, conversion and swizzles

Each vector type has `ZERO`, `ONE`, `MIN`, `MAX` and the axes `X Y Z W`. Signed types add `NEG_ONE` and `NEG_X` to `NEG_W`. `BVec` types have `TRUE` and `FALSE`. Matrices have `IDENTITY` and `ZERO`, and quaternions and affine transforms have `IDENTITY`.

- `convert(To, value)` changes the element type or moves between `Vec3` and `Vec3A`. Floats convert to integers by truncating toward zero. It also resizes matrices (`convert(Mat3, m4)` keeps the top-left corner) and moves between `Mat3` and `Mat3A`, `Affine3` and `Affine3A`, turns a `Quat` into a `Vec4` and back, and turns an `Affine3` into a `Mat4` and back.
- `extend(v, w)` adds an element and `truncate(v)` drops the last one.
- `swizzle(v, "zyx")` picks elements by letter (`xyzw` or `rgba`), 2 to 4 of them. A letter past the end of `v` fails to compile.
- `splat(Vec3, 2)` repeats one value.

## Scalar math

Linear has the scalar functions and constants game code needs, so `#import "Extensions/Linear"` stands alone.

| Group | Names |
| --- | --- |
| Constants | `PI TAU HALF_PI EPSILON` as `float32`; `DPI DTAU DHALF_PI DEPSILON` as `float64` |
| Trigonometry | `sin cos tan asin acos atan atan2` |
| Roots and powers | `sqrt exp log pow` |
| Rounding | `floor ceil round trunc fract` |
| Any number | `abs sign min max clamp`, for floats and integers, giving the argument's type; `abs` of an unsigned integer is a compile error |
| Floats | `mix(a, b, t)`, `recip` |

The functions take a `float32` or a `float64` and return the same type, and `is_nan` tests a float. `abs`, `floor` and the others also take vectors. `round` rounds halves away from zero.

A program that imports `Math` as well calls these without qualifying them: a call finds the module imported first, and both give the same bits for the same arguments, which `tests/scalars.jai` checks against `Math` on random inputs. `sin cos sqrt floor ceil round trunc abs` are compiler intrinsics, and the others run the same code as `Math`.

`TAU` is exactly `2 * PI`. Without `Math`, `abs(-3)` is an `s64` and `abs(x)` for a `u32` does not compile. With `Math` imported, its `float32` `abs` takes a bare integer literal, so type the literal (`abs(cast(s32) -3)`).

## Vector procedures

| Group | Procedures |
| --- | --- |
| Operators | `+ - * /` elementwise and with a scalar on either side, `%` for integer vectors, unary `-`, `==`, `v[i]` |
| Geometry | `dot cross length length_squared distance distance_squared normalize normalize_or normalize_or_zero is_normalized clamp_length angle_between project reject reflect refract any_perpendicular any_orthonormal_pair project_normalized reject_normalized slerp rotate_towards` |
| 2D | `perp perp_dot signed_angle from_angle to_angle rotate` |
| Elementwise | `min max clamp abs sign floor ceil round trunc fract recip mix midpoint move_towards sqrt exp log pow sin cos rem_euclid div_euclid` |
| Positions | `min_position max_position` give the index of the smallest or largest element |
| Reductions | `min_element max_element element_sum element_product` |
| Comparisons | `less less_eq greater greater_eq equal not_equal` return a `BVec`; `all any select` use one |
| Checks | `is_finite is_nan approx_equal` |

`midpoint(a, b)` is halfway between two points, and `move_towards(current, target, max_distance)` steps toward `target` without passing it. `mix(a, b, t)` interpolates; it is named as in GLSL so that it does not compete with `Math`'s generic `lerp`. `round` rounds halves away from zero, and `fract(v)` is `v - floor(v)`.

## Matrices

- Building: `from_cols`, `from_rows`, `diagonal`, `translation`, `scale` (a vector, or one number for a `Mat4` or `Affine`), `rotation_x/y/z`, `rotation` (2D), `from_axis_angle`, `from_quat`, `from_euler`, `from_scale_rotation_translation` (the scale is a vector or one number), `from_rotation_translation`, and for 2D `from_scale_angle_translation` (`Mat3`, `Affine2`) and `from_scale_angle` (`Mat2`).
- Reading: `row`, `transpose`, `determinant`, `inverse`, `to_euler`, `to_scale_rotation_translation`, `to_scale_angle_translation`.
- Using: `m * v`, `m * m`, `m * s`, `m / s`, `transform_point` (applies the translation), `transform_vector` (does not), `project_point` (divides by `w`).

`inverse(m)` returns the inverse and `ok`. A matrix with a zero determinant, or one whose inverse would not be finite, gives `ZERO` and `false`.

`Euler_Order` names the axis order of intrinsic rotations: `.YXZ` with angles `a, b, c` is `rotation_y(a) * rotation_x(b) * rotation_z(c)`, the yaw-pitch-roll order for Y up. `to_euler` reads the angles back; at gimbal lock it puts the whole turn in the first angle.

## Quaternions

`Quat * Quat` composes, `Quat * Vec3` rotates. The rest: `rotation_x/y/z`, `from_axis_angle`, `from_euler`, `from_mat`, `from_rotation_arc`, `from_rotation_arc_2d`, `from_scaled_axis`, `to_scaled_axis`, `to_axis_angle`, `to_euler`, `conjugate`, `inverse`, `normalize`, `normalize_or`, `dot`, `length`, `angle_between`, `is_near_identity`, `rotate_towards`, `slerp` and `nlerp`. `slerp`, `nlerp` and `rotate_towards` take the shorter way round.

## Cameras and projections

| Procedure | Depth range | Use |
| --- | --- | --- |
| `perspective_rh_zo`, `perspective_lh_zo` | 0 to 1 | WebGPU, Vulkan, Metal, Direct3D |
| `perspective_rh_no`, `perspective_lh_no` | -1 to 1 | OpenGL |
| `perspective_infinite_reverse_rh_zo`, `_lh_zo` | 1 at the near plane, 0 at infinity | reverse-Z depth buffers |
| `perspective_infinite_rh_zo`, `_lh_zo` | 0 at the near plane, 1 at infinity | a far plane at infinity |
| `frustum_rh_zo`, `_lh_zo`, `_rh_no`, `_lh_no` | as above | off-center projections, from the edges of the near plane |
| `orthographic_rh_zo`, `_lh_zo`, `_rh_no`, `_lh_no` | as above | 2D and shadow maps |

`look_at_rh`, `look_at_lh`, `look_to_rh` and `look_to_lh` build a view as a `Mat4` or an `Affine3`. As a `Mat3` or `Quat` they give only the rotation, and `look_to_rh(Quat, direction, up)` takes no eye. None of the projections flip Y; for Vulkan's Y-down clip space, scale Y by -1.

## Tests

The tests are in `stdlib/Extensions/Linear/tests/`:

- `scalars.jai` checks the scalar functions against `Math` and `Basic` on random inputs, `with-math.jai` and `with-math-last.jai` call the shared names with both modules imported, and `additions.jai` covers `%`, `recip`, `midpoint`, `move_towards`, `Mat / scalar`, one-number scales, `Quat` `normalize_or` and the rotation-only `look_at`.
- `vectors.jai`, `matrices.jai`, `quaternions.jai`, `affine.jai`, `cameras.jai` and `euler.jai` are translated from glam's own tests; `tests/LICENSE-glam` holds glam's license.
- `padded.jai` runs every `Mat3A` and `Affine3A` operation against the packed type; `gameplay.jai` covers frustums, rotation vectors, `slerp`, Euclidean remainders and 2D placements; `literal-types.jai` checks the types that bare literals get.
- `properties.jai` checks invariants on random inputs, such as `inverse(m) * m` being the identity and Euler angles reading back unchanged.
- `expected-values.jai` compares against values computed in Python: exact fractions for integer matrices, and float64 for rotations, slerp, placements and projections.
- `compile_fail/` checks the messages for mixed element types, bad swizzles and size mismatches.

```sh
jacket test --path stdlib/Extensions/Linear
```

`tools/generators/generate_linear_expected.py` writes `tests/data/expected.jai`. It needs only the Python standard library. After changing the cases, regenerate the file and commit it:

```sh
PYTHONPATH=tools python3 tools/generators/generate_linear_expected.py --formatter path/to/jaifmt
```

`tools/generators/check_generated.py` fails CI when the committed file differs from what the generator writes.

## Pitfalls

- `normalize(v)` multiplies by a `float32` reciprocal of the length, as glam does. `Math` divides each element in `float64`, so the results can differ in the last bit; compare with `approx_equal`.
- `scale(Mat3, 2.0)` does not compile, because a `Mat3` can be a 3D scale or a 2D transform. Use `scale(Mat3, Vec2.{ 2, 2 })` or `scale(Mat3, Vec3.{ 2, 2, 2 })`.

## Limits

- The code is scalar. The `SIMD` module showed no gain for 3- and 4-element operations.

## Credits

The types, names and conventions follow [glam](https://github.com/bitshifter/glam-rs) (MIT OR Apache-2.0). The license texts are `LICENSE-glam-MIT` and `LICENSE-glam-APACHE` in `stdlib/Extensions/Linear/`. The tests in `vectors.jai`, `matrices.jai`, `quaternions.jai`, `affine.jai`, `cameras.jai` and `euler.jai` are translated from glam's tests. See [Third-party material](../third-party.md) for every credit in the repository.
