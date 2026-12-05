// A 2D vector with fields `x` and `y`, also reachable as the array `component`. Supports `+ - * /` (component-wise or by a scalar), unary `-`, `==`, and the procedures `dot`, `length`, `distance`, `lerp`, `min`, `max`, `abs`, `unit_vector` and `rotate`.
//
// ```jai
// v := Vector2.{ 3, 4 };
// assert(v.x == 3 && v.component[1] == 4);
// assert(length(v) == 5);
// assert(v * 2 == xy(6, 8));
// ```
// Sources: [@jblow-stream-2025-04-19-ball-passing, 0:17:38], [@jblow-2023-05-15-treemap-viewer-part-3, 1:32:11], [@steven-mccauley-2026-11-23-learning-jai-programming-episode-6, 0:41:02]
Vector2 :: struct {
    x, y: float;
    #overlay(x) component: [2] float;
}

// A 3D vector with fields `x`, `y`, `z`, also reachable as the array `component`; `xy` and `yz` view two of the fields as a `Vector2`. Supports `+ - * /` (component-wise or by a scalar, including a `float64` scalar that is narrowed to `float`), unary `-`, `==`, and the procedures `dot`, `cross`, `length`, `distance`, `lerp`, `min`, `max`, `abs`, `unit_vector` and `rotate` (by a quaternion).
//
// ```jai
// v := Vector3.{ 1, 2, 3 };
// assert(v.xy == xy(1, 2) && v.yz == xy(2, 3));
// assert(v / 2 == xyz(0.5, 1, 1.5));
// assert(-v == xyz(-1, -2, -3));
// ```
// Sources: [@mimhufford/adventofcode, 2016/03.jai:3], [@4iwen/raytracing, color.jai:3], [@jai-toolbox/tbx, lighting/module.jai:12]
Vector3 :: struct {
    x, y, z: float;
    #overlay(x) xy: Vector2;
    #overlay(y) yz: Vector2;
    #overlay(x) component: [3] float;
}

// A 4D vector with fields `x`, `y`, `z`, `w`, also reachable as the array `component`; `xy`, `yz`, `zw` view pairs as a `Vector2` and `xyz`, `yzw` triples as a `Vector3`. It is also the homogeneous coordinate type that `Matrix4` multiplies. Supports the same operators and procedures as `Vector3` except `cross` and `rotate`.
//
// ```jai
// v := Vector4.{ 1, 2, 3, 4 };
// assert(v.xyz == xyz(1, 2, 3) && v.zw == xy(3, 4));
// assert(dot(v, v) == 30);
// ```
// Sources: [@jai-toolbox/math, module.jai:352], [@ninadsachania/elementary-cellular-automaton, modules/raylib/raylib.jai:1364], [@ninadsachania/snowflake-recursion, modules/raylib/raylib.jai:1364]
Vector4 :: struct {
    x, y, z, w: float;
    #overlay(x) component: [4] float;
    #overlay(x) xy: Vector2;
    #overlay(y) yz: Vector2;
    #overlay(z) zw: Vector2;
    #overlay(x) xyz: Vector3;
    #overlay(y) yzw: Vector3;
}

// A rotation as `x, y, z, w`, with the vector part in `xyz` and the scalar part last. A default `Quaternion.{}` is the identity (`w` is 1). A unit quaternion rotates; the procedures that expect one (`rotate`, `set_rotation`) do not normalize it, so call `normalize_or_identity` after arithmetic that drifts.
//
// `a * b` is the Hamilton product and applies `b`'s rotation first. Also supports `+`, `-`, unary `-`, `* float` and `==`, which act on the four components.
//
// ```jai
// q: Quaternion;
// set_from_axis_and_angle(*q, xyz(0, 0, 1), PI / 2); // quarter turn about z
// v := rotate(xyz(1, 0, 0), q);
// assert(abs(v.x) < 0.0001 && abs(v.y - 1) < 0.0001);
// assert(Quaternion.{} == Quaternion.{ 0, 0, 0, 1 });
// ```
// Sources: [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 1:37:55], [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso, 1:37:55], [@jai-toolbox/math, module.jai:527]
Quaternion :: struct {
    x, y, z: float;
    w := 1.0;
    #overlay(x) xyz: Vector3;
    #overlay(x) component: [4] float;
}

// A complex number as a `Vector2` (`x` real, `y` imaginary), declared `#type,isa Vector2`: a distinct type that converts to `Vector2` where one is expected, so `length`, `dot` and the vector operators accept it. The module defines no complex multiplication or division of its own.
//
// ```jai
// c: Complex;
// c.x = 3;
// c.y = 4;
// assert(length(c) == 5);
// ```
Complex :: #type,isa Vector2;

// A plane `a*x + b*y + c*z + d = 0` stored as `a, b, c, d`; `normal` is the `(a, b, c)` part and `vector4` the four coefficients. `plane_dot(plane, point)` is the signed distance from the point to the plane when `normal` has length 1, positive on the side the normal points to.
//
// ```jai
// p := make_plane(xyz(0, 1, 0), xyz(0, 2, 0)); // the plane y = 2
// assert(p.d == -2 && p.normal == xyz(0, 1, 0));
// assert(plane_dot(p, xyz(5, 3, 5)) == 1);
// ```
// Sources: [@irvingwash/metal, modules/More_Math/module.jai:9], [@kujukuju/jaiphysx, module_macos.jai:3511], [@kujukuju/jaimath, module.jai:140]
Plane3 :: struct {
    a, b, c, d: float;
    #overlay(a) #as vector4: Vector4;
    #overlay(a) normal: Vector3;
}

// A plain two-float struct with `x` and `y`, used as an interface type: a procedure taking `$T/interface AnyVector2` accepts any struct with those fields, not just `Vector2`.
// Sources: [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 2:59:17]
AnyVector2 :: struct {
    x, y: float;
}

// A 2x2 matrix, row-major: `_11, _12, _21, _22`, also `v[row]` as `Vector2` rows, `coef[row][col]` and `floats[4]`. `Matrix2 * Vector2` multiplies by a column vector, and `Matrix2 * Matrix2` is the matrix product (`a * b` applies `b` first).
//
// ```jai
// m := Matrix2.{ 0, -1, 1, 0 }; // quarter turn counter-clockwise
// assert(m * xy(1, 0) == xy(0, 1));
// assert(m * m == Matrix2.{ -1, 0, 0, -1 });
// ```
// Sources: [@irvingwash/metal, source/convertation/gltf_converter.jai:642], [@beattiecameron/gltf_parser, module.jai:968], [@sjbarras/gltf_parser, module.jai:1026]
Matrix2 :: struct {
    _11, _12, _21, _22: float;
    #overlay(_11) v: [2] Vector2;
    #overlay(_11) coef: [2][2] float;
    #overlay(_11) floats: [4] float;
    Row_Type :: Vector2;
    Column_Type :: Vector2;
    IsMatrixFromMathModule :: true;
}

// The 2x2 identity: ones on the diagonal, zeros elsewhere.
// Sources: [@clorl/graph.jai, draw.jai:163], [@ajper256/non_euclidean_thesis, hyperbolic___benchmark.jai:118]
Matrix2_Identity :: Matrix2.{ _11 = 1, _22 = 1 };

// A plain struct of the four fields `_11` to `_22`, used as an interface type for procedures that accept any 2x2 matrix.
// Sources: [@jblow-stream-2023-07-12-treemap-viewer-part-3, 3:37:01], [@jblow-2023-05-15-treemap-viewer-part-3, 3:33:00]
AnyMatrix2 :: struct {
    _11, _12, _21, _22: float;
}

// A 3x3 matrix, row-major: `_11` to `_33`, also `v[row]` as `Vector3` rows, `coef[row][col]` and `floats[9]`. `Matrix3 * Vector3` multiplies by a column vector, `Matrix3 * Matrix3` is the product, and `+`, `-` and `* float` work element by element. A rotation matrix of a quaternion is made by `rotation_matrix(Matrix3, q)`.
//
// ```jai
// m := Matrix3_Identity;
// m._13 = 5; // row 1, column 3
// assert(m.v[0] == xyz(1, 0, 5) && m.coef[0][2] == 5 && m.floats[2] == 5);
// assert(m * xyz(1, 1, 1) == xyz(6, 1, 1));
// ```
// Sources: [@jblow-stream-2023-07-12-treemap-viewer-part-3, 3:34:29], [@reddit-2023-12-13-im-porting-piece-code-that-was-kd7mqds], [@ostef/linalg, matrix.jai:68]
Matrix3 :: struct {
    _11, _12, _13, _21, _22, _23, _31, _32, _33: float;
    #overlay(_11) v: [3] Vector3;
    #overlay(_11) coef: [3][3] float;
    #overlay(_11) floats: [9] float;
    Row_Type :: Vector3;
    Column_Type :: Vector3;
    IsMatrixFromMathModule :: true;
}

// The 3x3 identity: ones on the diagonal, zeros elsewhere.
// Sources: [@jblow-2023-05-15-treemap-viewer-part-3, 3:33:13], [@autols/autolib, physics.jai:105], [@breush/lava-jai, modules/Chamber/linear-algebra/mat.jai:126]
Matrix3_Identity :: Matrix3.{ _11 = 1, _22 = 1, _33 = 1 };

// A plain struct of the nine fields `_11` to `_33`, used as an interface type: `transform_vector`, `scale`, `set_rotation` and others accept any struct with those fields, which includes `Matrix4`.
// Sources: [@breush/lava-jai, modules/Chamber/linear-algebra/mat.jai:141], [@ostef/gizmo, math.jai:483]
AnyMatrix3 :: struct {
    _11, _12, _13, _21, _22, _23, _31, _32, _33: float;
}

// A 3x4 affine transform, row-major: three rows of four (`_11` to `_34`), so there is no bottom row and the transform is a rotation or scale part in the left 3x3 and a translation in `_14`, `_24`, `_34`. Rows are `Vector4`, columns have three entries. `Matrix4x3 * Vector4` gives a `Vector3`, and `Matrix4x3 * Matrix4x3` composes two transforms.
//
// ```jai
// m := Matrix4x3_Identity;
// m._14 = 7;
// assert(m * xyzw(1, 2, 3, 1) == xyz(8, 2, 3)); // w = 1 picks up the translation
// assert(m * xyzw(1, 2, 3, 0) == xyz(1, 2, 3)); // w = 0 is a direction
// ```
// Sources: [@jblow-2023-05-15-treemap-viewer-part-3, 3:33:05], [@breush/lava-jai, modules/Chamber/linear-algebra/mat.jai:4], [@bhattaraiashish/pixl, source/scene.jai:2050]
Matrix4x3 :: struct {
    _11, _12, _13, _14, _21, _22, _23, _24, _31, _32, _33, _34: float;
    #overlay(_11) v: [3] Vector4;
    #overlay(_11) coef: [3][4] float;
    #overlay(_11) floats: [12] float;
    Row_Type :: Vector4;
    Column_Type :: Vector3;
    IsMatrixFromMathModule :: true;
}

// The affine identity: ones on the diagonal and a zero translation.
Matrix4x3_Identity :: Matrix4x3.{ _11 = 1, _22 = 1, _33 = 1 };

// A plain struct of the twelve fields `_11` to `_34`, used as an interface type: `transform_point` accepts any struct with those fields, which includes `Matrix4`.
// Sources: [@breush/lava-jai, modules/Chamber/linear-algebra/mat.jai:40]
AnyMatrix4x3 :: struct {
    _11, _12, _13, _14, _21, _22, _23, _24, _31, _32, _33, _34: float;
}

// A 4x4 matrix, row-major: `_11` to `_44`, also `v[row]` as `Vector4` rows, `coef[row][col]`, `floats[16]` and `mat4x3` for the top three rows. It is the type for model, view and projection transforms: vectors are columns, `m * v` transforms `v`, `a * b` applies `b` first, and the translation lives in `_14`, `_24`, `_34`. `Matrix4 * Vector4` gives a `Vector4`.
//
// Upload it to a graphics API as it is: the 16 floats in memory are row 1 first, which a column-major API reads as the transpose, so transpose it or tell the API the data is row-major.
//
// ```jai
// t := make_translation_matrix4(xyz(1, 2, 3));
// s := make_scale_matrix4(xyz(2, 2, 2));
// m := t * s; // scale first, then translate
// assert(m * xyzw(1, 1, 1, 1) == xyzw(3, 4, 5, 1));
// assert(m.v[0] == xyzw(2, 0, 0, 1));
// ```
// Sources: [@ninadsachania/elementary-cellular-automaton, modules/raylib/raylib.jai:295], [@ninadsachania/snowflake-recursion, modules/raylib/raylib.jai:295], [@wz-wahffle/n64, modules/Raylib/raylib.jai:295]
Matrix4 :: struct {
    _11, _12, _13, _14, _21, _22, _23, _24, _31, _32, _33, _34, _41, _42, _43, _44: float;
    #overlay(_11) v: [4] Vector4;
    #overlay(_11) coef: [4][4] float;
    #overlay(_11) floats: [16] float;
    #overlay(_11) mat4x3: Matrix4x3;
    Row_Type :: Vector4;
    Column_Type :: Vector4;
    IsMatrixFromMathModule :: true;
}

// The 4x4 identity: ones on the diagonal, zeros elsewhere.
//
// ```jai
// v := xyz(1, 2, 3);
// assert(transform_point(Matrix4_Identity, v) == v);
// ```
// Sources: [@jblow-stream-2022-07-31-value-go-brrrrrrr, 0:43:51], [@beattiecameron/gltf_parser, module.jai:879], [@colinbellino/sokol-jai, examples/math.jai:6]
Matrix4_Identity :: Matrix4.{ _11 = 1, _22 = 1, _33 = 1, _44 = 1 };

// A marker struct that matches every matrix type of this module (`Matrix2`, `Matrix3`, `Matrix4x3`, `Matrix4`); use it as `$T/interface AnyMatrix` to write one procedure for all of them, which can then rely on `floats` and `coef`.
// Sources: [@jblow-stream-2023-07-12-treemap-viewer-part-3, 3:37:01], [@jblow-2023-05-15-treemap-viewer-part-3, 3:33:00]
AnyMatrix :: struct {
    IsMatrixFromMathModule :: true;
}
