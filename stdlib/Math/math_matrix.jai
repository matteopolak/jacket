#import "Basic";
// The `i`th row of the matrix, counting from 0.
//
// - m: the matrix.
// - i: the row index, 0 to 3.

// Row `i` (0-based) of a `Matrix4` as a `Vector4`. No range check.
//
// ```jai
// m := Matrix4_Identity;
// m._14 = 5;
// assert(row(m, 0) == xyzw(1, 0, 0, 5));
// ```
// Sources: [@tracemyers/vai, src/editor_view.jai:1012], [@kevinw/peel, tools/meta_grid.jai:223], [@danieltan1517/orange-xiangqi, board.jai:824]
row :: (m: Matrix4, i: int) -> Vector4 {
    return m.v[i];
}

// The `i`th column of the matrix, counting from 0.
//
// - m: the matrix.
// - i: the column index, 0 to 3.

// Column `i` (0-based) of a `Matrix4` as a `Vector4`. Column 3 is the translation. No range check.
//
// ```jai
// m := make_translation_matrix4(xyz(1, 2, 3));
// assert(column(m, 3) == xyzw(1, 2, 3, 1));
// ```
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:153], [@sehgel/jai_snake, src/physics.jai:35], [@dirthutgames/emberborn-voxel, src/voxel/voxel_edit.jai:111]
column :: (m: Matrix4, i: int) -> Vector4 {
    return .{ m.coef[0][i], m.coef[1][i], m.coef[2][i], m.coef[3][i] };
}

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@bsalmon842/bs_modules, Matrices/module.jai:39], [@alecgoncharow/tinyrenderer-jai, src/draw.jai:119]
multiply :: (m: Matrix4, v: Vector4) -> Vector4 {
    return .{ dot(m.v[0], v), dot(m.v[1], v), dot(m.v[2], v), dot(m.v[3], v) };
}

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@bsalmon842/bs_modules, Matrices/module.jai:39], [@alecgoncharow/tinyrenderer-jai, src/draw.jai:119]
multiply :: (m: Matrix4x3, v: Vector4) -> Vector3 {
    return .{ dot(m.v[0], v), dot(m.v[1], v), dot(m.v[2], v) };
}

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@bsalmon842/bs_modules, Matrices/module.jai:39], [@alecgoncharow/tinyrenderer-jai, src/draw.jai:119]
multiply :: (m: Matrix2, v: Vector2) -> Vector2 {
    return .{ dot(m.v[0], v), dot(m.v[1], v) };
}

// Returns whether every element of `a` equals the matching element of `b`.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:130], [@beattiecameron/gltf_parser, example.jai:63], [@sjbarras/gltf_parser, example.jai:63]
operator == :: (a: Matrix2, b: Matrix2) -> bool {
    for 0..3 if a.floats[it] != b.floats[it] return false;
    return true;
}

// Returns whether every element of `a` equals the matching element of `b`.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:130], [@beattiecameron/gltf_parser, example.jai:63], [@sjbarras/gltf_parser, example.jai:63]
operator == :: (a: Matrix3, b: Matrix3) -> bool {
    for 0..8 if a.floats[it] != b.floats[it] return false;
    return true;
}

// Returns whether every element of `a` equals the matching element of `b`.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:130], [@beattiecameron/gltf_parser, example.jai:63], [@sjbarras/gltf_parser, example.jai:63]
operator == :: (a: Matrix4, b: Matrix4) -> bool {
    for 0..15 if a.floats[it] != b.floats[it] return false;
    return true;
}

// The same as [multiply]: applies `a` to the column vector `b`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Matrix2, b: Vector2) -> Vector2 {
    return multiply(a, b);
}

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@bsalmon842/bs_modules, Matrices/module.jai:39], [@alecgoncharow/tinyrenderer-jai, src/draw.jai:119]
multiply :: (m: $T/interface AnyMatrix3, v: Vector3) -> Vector3 {
    return .{ m._11 * v.x + m._12 * v.y + m._13 * v.z, m._21 * v.x + m._22 * v.y + m._23 * v.z, m._31 * v.x + m._32 * v.y + m._33 * v.z };
}

// Applies the matrix to `v`, ignoring any translation.
//
// - m: the matrix.
// - v: the vector to transform.

// Transforms a direction by the 3x3 part of a matrix (`Matrix3`, `Matrix4`, `Matrix4x3`): rotation and scale apply, translation does not. Use `transform_point` for positions.
//
// ```jai
// m := make_translation_matrix4(xyz(10, 0, 0));
// assert(transform_vector(m, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@kujukuju/kodajai, src/3d/Model.jai:365], [@bhattaraiashish/pixl, source/intersect.jai:166], [@kujukuju/kodaphysics, src/GjkBullet.jai:223]
transform_vector :: (m: $T/interface AnyMatrix3, v: Vector3) -> Vector3 {
    return multiply(m, v);
}

// Applies the matrix to `v` and then adds its translation column.
//
// - m: the matrix.
// - v: the point to transform.

// Transforms a position by the 3x3 part of a `Matrix4` or `Matrix4x3` and then adds its translation column, treating the point as having `w = 1`. There is no perspective divide, so for a projection matrix multiply a `Vector4` and divide by `w` yourself.
//
// ```jai
// m := make_translation_matrix4(xyz(10, 0, 0));
// assert(transform_point(m, xyz(1, 2, 3)) == xyz(11, 2, 3));
// ```
// Sources: [@kujukuju/kodajai, src/3d/InstancedModel.jai:316], [@bhattaraiashish/pixl, source/scene.jai:408], [@kujukuju/kodaphysics, src/GjkBullet.jai:254]
transform_point :: (m: $T/interface AnyMatrix4x3, v: Vector3) -> Vector3 {
    r := multiply(m, v);
    return r + xyz(m._14, m._24, m._34);
}

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@bsalmon842/bs_modules, Matrices/module.jai:39], [@alecgoncharow/tinyrenderer-jai, src/draw.jai:119]
multiply :: (m: Matrix2, n: Matrix2) -> Matrix2 {
    r: Matrix2;
    for i: 0..1 for j : 0..1 for k : 0..1 r.coef[i][j] += m.coef[i][k] * n.coef[k][j];
    return r;
}

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@bsalmon842/bs_modules, Matrices/module.jai:39], [@alecgoncharow/tinyrenderer-jai, src/draw.jai:119]
multiply :: (m: Matrix3, n: Matrix3) -> Matrix3 {
    r: Matrix3;
    for i: 0..2 for j : 0..2 for k : 0..2 r.coef[i][j] += m.coef[i][k] * n.coef[k][j];
    return r;
}

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@bsalmon842/bs_modules, Matrices/module.jai:39], [@alecgoncharow/tinyrenderer-jai, src/draw.jai:119]
multiply :: (m: Matrix4, n: Matrix4) -> Matrix4 #no_alias {
    r: Matrix4;
    for i: 0..3 for j : 0..3 for k : 0..3 r.coef[i][j] += m.coef[i][k] * n.coef[k][j];
    return r;
}

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@bsalmon842/bs_modules, Matrices/module.jai:39], [@alecgoncharow/tinyrenderer-jai, src/draw.jai:119]
multiply :: (m: Matrix4, n: Matrix3) -> Matrix4 {
    return multiply(m, make_matrix4(n));
}

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@bsalmon842/bs_modules, Matrices/module.jai:39], [@alecgoncharow/tinyrenderer-jai, src/draw.jai:119]
multiply :: (m: Matrix4, n: Matrix4x3) -> Matrix4 {
    r := make_matrix4(n);
    r._14 = n._14;
    r._24 = n._24;
    r._34 = n._34;

    return multiply(m, r);
}

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@bsalmon842/bs_modules, Matrices/module.jai:39], [@alecgoncharow/tinyrenderer-jai, src/draw.jai:119]
multiply :: (m: Matrix4x3, n: Matrix4) -> Matrix4 {
    r := make_matrix4(m);
    r._14 = m._14;
    r._24 = m._24;
    r._34 = m._34;

    return multiply(r, n);
}

// Multiplies a vector by a scalar (`v * f`), or applies a matrix to a column vector (`m * v`) or to another matrix (`a * b`). The operator `*` is the same for every pairing here: this is the named form of it, convenient to pass as a procedure. See each matrix type for the shapes.
//
// ```jai
// assert(multiply(xyz(1, 2, 3), 2) == xyz(2, 4, 6));
// assert(multiply(Matrix3_Identity, xyz(1, 2, 3)) == xyz(1, 2, 3));
// ```
// Sources: [@gufnz/jai, pokeNameBug.jai:19], [@bsalmon842/bs_modules, Matrices/module.jai:39], [@alecgoncharow/tinyrenderer-jai, src/draw.jai:119]
multiply :: (m: Matrix4x3, n: Matrix4x3) -> Matrix4x3 {
    r := multiply(m, make_affine4(n));
    return r.mat4x3;
}

// The upper-left 3x3 part of `m`.
//
// - m: the matrix to copy from.

// The upper-left 3x3 of any matrix with those fields, as a `Matrix3`.
//
// ```jai
// m := make_translation_matrix4(xyz(1, 2, 3));
// assert(make_matrix3(m) == Matrix3_Identity);
// ```
// Sources: [@irvingwash/metal, modules/Renderer/model_pass.jai:514], [@irvingwash/mechjet, modules/Renderer/renderer.jai:282], [@irvingwash/meshuggah, modules/Renderer/renderer.jai:244]
make_matrix3 :: (m: $T/interface AnyMatrix3) -> Matrix3 {
    return .{ m._11, m._12, m._13, m._21, m._22, m._23, m._31, m._32, m._33 };
}

// `m` as a 4x4 matrix. The extra row and column are those of the identity.
//
// - m: the matrix to copy from.

// Extends a 3x3 matrix to a `Matrix4`: the 3x3 in the corner, zero translation, and 1 at `_44`.
//
// ```jai
// m := make_matrix4(Matrix3_Identity);
// assert(m == Matrix4_Identity);
// ```
// Sources: [@bhattaraiashish/pixl, source/intersect.jai:189], [@evocn/eon, source/graphics/shader.jai:98], [@brokenprogrammer/quake-mdl-viewer, source/render.jai:640]
make_matrix4 :: (m: $T/interface AnyMatrix3) -> Matrix4 {
    return .{ m._11, m._12, m._13, 0, m._21, m._22, m._23, 0, m._31, m._32, m._33, 0, 0, 0, 0, 1 };
}

// The matrix with rows and columns swapped.
//
// - m: the matrix.

// The transpose of a `Matrix3` or `Matrix4` (rows become columns), as a new matrix; given a pointer, it transposes in place. For a rotation matrix the transpose is the inverse.
//
// ```jai
// m := Matrix3.{ 1, 2, 3, 4, 5, 6, 7, 8, 9 };
// t := transpose(m);
// assert(t._12 == 4 && t._21 == 2);
// transpose(*m);
// assert(m == t);
// ```
// Sources: [@autols/autolib, imgui_sdl_gl.jai:85], [@carterhall/ender, main.jai:307], [@sjbarras/gltf_parser, module.jai:1545]
transpose :: (m: Matrix3) -> Matrix3 {
    r: Matrix3;
    for i: 0..2 for j : 0..2 r.coef[i][j] = m.coef[j][i];
    return r;
}

// The matrix with rows and columns swapped.
//
// - m: the matrix.

// The transpose of a `Matrix3` or `Matrix4` (rows become columns), as a new matrix; given a pointer, it transposes in place. For a rotation matrix the transpose is the inverse.
//
// ```jai
// m := Matrix3.{ 1, 2, 3, 4, 5, 6, 7, 8, 9 };
// t := transpose(m);
// assert(t._12 == 4 && t._21 == 2);
// transpose(*m);
// assert(m == t);
// ```
// Sources: [@autols/autolib, imgui_sdl_gl.jai:85], [@carterhall/ender, main.jai:307], [@sjbarras/gltf_parser, module.jai:1545]
transpose :: (m: Matrix4) -> Matrix4 {
    r: Matrix4;
    for i: 0..3 for j : 0..3 r.coef[i][j] = m.coef[j][i];
    return r;
}

// Swaps rows and columns in place.
//
// - m: the matrix to change.

// The transpose of a `Matrix3` or `Matrix4` (rows become columns), as a new matrix; given a pointer, it transposes in place. For a rotation matrix the transpose is the inverse.
//
// ```jai
// m := Matrix3.{ 1, 2, 3, 4, 5, 6, 7, 8, 9 };
// t := transpose(m);
// assert(t._12 == 4 && t._21 == 2);
// transpose(*m);
// assert(m == t);
// ```
// Sources: [@autols/autolib, imgui_sdl_gl.jai:85], [@carterhall/ender, main.jai:307], [@sjbarras/gltf_parser, module.jai:1545]
transpose :: (m: *Matrix3) {
    m.* = transpose(m.*);
}

// Swaps rows and columns in place.
//
// - m: the matrix to change.

// The transpose of a `Matrix3` or `Matrix4` (rows become columns), as a new matrix; given a pointer, it transposes in place. For a rotation matrix the transpose is the inverse.
//
// ```jai
// m := Matrix3.{ 1, 2, 3, 4, 5, 6, 7, 8, 9 };
// t := transpose(m);
// assert(t._12 == 4 && t._21 == 2);
// transpose(*m);
// assert(m == t);
// ```
// Sources: [@autols/autolib, imgui_sdl_gl.jai:85], [@carterhall/ender, main.jai:307], [@sjbarras/gltf_parser, module.jai:1545]
transpose :: (m: *Matrix4) {
    m.* = transpose(m.*);
}

// An identity matrix of type `T`.
//
// - T: the matrix type.

// A new identity matrix of the matrix type `T`.
//
// ```jai
// assert(identity_of(Matrix4) == Matrix4_Identity);
// ```
// Sources: [@autols/autolib, physics.jai:628], [@shimusa/jai-tools, veci.jai:8], [@autols/lostarkhelper, src/render.jai:30]
identity_of :: ($T: Type) -> T {
    r: T;
    identity(*r);
    return r;
}

// Sets the matrix to the identity, in place.
//
// - m: the matrix to change.

// Sets the matrix `m` points to the identity, for any of the matrix types. `Matrix4x3` and `Matrix4` get zero translation.
//
// ```jai
// m: Matrix3;
// m._12 = 4;
// identity(*m);
// assert(m == Matrix3_Identity);
// ```
// Sources: [@kevinw/jai-gpu, ir_pipeline/ir_util.jai:320], [@kevinw/jaitro, src/main.jai:119]
identity :: (m: *$T/interface AnyMatrix) {
    m.* = .{};
    m._11 = 1;
    m._22 = 1;
    #if T != Matrix2 m._33 = 1;
    #if T == Matrix4 m._44 = 1;
}

// A matrix that scales each axis by the matching part of `v`.
//
// - v: the scale on x, y and z.

// A `Matrix4` that scales x, y and z by the components of `v` and leaves the translation at zero.
//
// ```jai
// m := make_scale_matrix4(xyz(2, 3, 4));
// assert(transform_point(m, xyz(1, 1, 1)) == xyz(2, 3, 4));
// ```
// Sources: [@irvingwash/metal, source/entity.jai:42], [@beattiecameron/gltf_parser, module.jai:1461], [@sjbarras/gltf_parser, module.jai:1552]
make_scale_matrix4 :: (v: Vector3) -> Matrix4 {
    r := Matrix4_Identity;
    r._11 = v.x;
    r._22 = v.y;
    r._33 = v.z;

    return r;
}

// `m` scaled by the same factor on all three axes.
//
// - m: the matrix.
// - s: the scale factor.

// Multiplies the columns of a matrix by `s` (all three) or by `v.x`, `v.y`, `v.z` respectively, which is `m * scale_matrix`: the scale is applied to points first, then `m`'s own transform. Works on `Matrix3` and `Matrix4`; a pointer scales in place. The translation column of a `Matrix4` is not scaled.
//
// ```jai
// m := Matrix3_Identity;
// scaled := scale(m, 2.0);
// assert(scaled * xyz(1, 1, 1) == xyz(2, 2, 2));
// m2 := scale(Matrix3_Identity, xyz(1, 2, 3));
// assert(m2 * xyz(1, 1, 1) == xyz(1, 2, 3));
// ```
// Sources: [@autols/autolib, physics.jai:628], [@4iwen/voxerra, engine/renderer/sprite_system.jai:187], [@dirthutgames/emberborn-voxel, src/entities/camera.jai:80]
scale :: (m: $T/interface AnyMatrix3, s: float) -> T {
    return scale(m, xyz(s));
}

// Scales the matrix by the same factor on all three axes, in place.
//
// - m: the matrix to change.
// - s: the scale factor.

// Multiplies the columns of a matrix by `s` (all three) or by `v.x`, `v.y`, `v.z` respectively, which is `m * scale_matrix`: the scale is applied to points first, then `m`'s own transform. Works on `Matrix3` and `Matrix4`; a pointer scales in place. The translation column of a `Matrix4` is not scaled.
//
// ```jai
// m := Matrix3_Identity;
// scaled := scale(m, 2.0);
// assert(scaled * xyz(1, 1, 1) == xyz(2, 2, 2));
// m2 := scale(Matrix3_Identity, xyz(1, 2, 3));
// assert(m2 * xyz(1, 1, 1) == xyz(1, 2, 3));
// ```
// Sources: [@autols/autolib, physics.jai:628], [@4iwen/voxerra, engine/renderer/sprite_system.jai:187], [@dirthutgames/emberborn-voxel, src/entities/camera.jai:80]
scale :: (m: *$T/interface AnyMatrix3, s: float) {
    m.* = scale(m.*, s);
}

// `m` scaled per axis.
//
// - m: the matrix.
// - v: the scale on x, y and z.

// Multiplies the columns of a matrix by `s` (all three) or by `v.x`, `v.y`, `v.z` respectively, which is `m * scale_matrix`: the scale is applied to points first, then `m`'s own transform. Works on `Matrix3` and `Matrix4`; a pointer scales in place. The translation column of a `Matrix4` is not scaled.
//
// ```jai
// m := Matrix3_Identity;
// scaled := scale(m, 2.0);
// assert(scaled * xyz(1, 1, 1) == xyz(2, 2, 2));
// m2 := scale(Matrix3_Identity, xyz(1, 2, 3));
// assert(m2 * xyz(1, 1, 1) == xyz(1, 2, 3));
// ```
// Sources: [@autols/autolib, physics.jai:628], [@4iwen/voxerra, engine/renderer/sprite_system.jai:187], [@dirthutgames/emberborn-voxel, src/entities/camera.jai:80]
scale :: (m: $T/interface AnyMatrix3, v: Vector3) -> T {
    r := m;
    r._11 *= v.x;
    r._21 *= v.x;
    r._31 *= v.x;
    r._12 *= v.y;
    r._22 *= v.y;
    r._32 *= v.y;
    r._13 *= v.z;
    r._23 *= v.z;
    r._33 *= v.z;

    #if T == Matrix4 {
        r._41 *= v.x;
        r._42 *= v.y;
        r._43 *= v.z;
    }

    return r;
}

// Scales the matrix per axis, in place.
//
// - m: the matrix to change.
// - v: the scale on x, y and z.

// Multiplies the columns of a matrix by `s` (all three) or by `v.x`, `v.y`, `v.z` respectively, which is `m * scale_matrix`: the scale is applied to points first, then `m`'s own transform. Works on `Matrix3` and `Matrix4`; a pointer scales in place. The translation column of a `Matrix4` is not scaled.
//
// ```jai
// m := Matrix3_Identity;
// scaled := scale(m, 2.0);
// assert(scaled * xyz(1, 1, 1) == xyz(2, 2, 2));
// m2 := scale(Matrix3_Identity, xyz(1, 2, 3));
// assert(m2 * xyz(1, 1, 1) == xyz(1, 2, 3));
// ```
// Sources: [@autols/autolib, physics.jai:628], [@4iwen/voxerra, engine/renderer/sprite_system.jai:187], [@dirthutgames/emberborn-voxel, src/entities/camera.jai:80]
scale :: (m: *$T/interface AnyMatrix3, v: Vector3) {
    m.* = scale(m.*, v);
}

// A matrix that moves points by `v`.
//
// - v: the offset on x, y and z.

// A `Matrix4` that moves points by `v`: the identity with `v` in the last column.
//
// ```jai
// m := make_translation_matrix4(xyz(1, 2, 3));
// assert(m._14 == 1 && m._24 == 2 && m._34 == 3);
// assert(m * xyzw(0, 0, 0, 1) == xyzw(1, 2, 3, 1));
// ```
// Sources: [@beattiecameron/gltf_parser, module.jai:1461], [@carterhall/ender, main.jai:244], [@sjbarras/gltf_parser, module.jai:1552]
make_translation_matrix4 :: (v: Vector3) -> Matrix4 {
    r := Matrix4_Identity;
    r._14 = v.x;
    r._24 = v.y;
    r._34 = v.z;

    return r;
}

// `m` with `t` added to its translation.
//
// - m: the matrix.
// - t: the offset on x, y and z.

// Adds `t` to the translation column of a `Matrix4` and returns the result; given a pointer it changes the matrix. The move is in the output space (after the matrix's own transform), so it equals `make_translation_matrix4(t) * m`.
//
// ```jai
// m := make_scale_matrix4(xyz(2, 2, 2));
// moved := translate(m, xyz(5, 0, 0));
// assert(transform_point(moved, xyz(1, 1, 1)) == xyz(7, 2, 2));
// ```
// Sources: [@grouflon/yae-jai, camera.jai:56], [@autols/autolib, physics.jai:628], [@sehgel/jai_snake, main.jai:1182]
translate :: (m: Matrix4, t: Vector3) -> Matrix4 {
    r := m;
    r._14 += t.x;
    r._24 += t.y;
    r._34 += t.z;

    return r;
}

// Adds `t` to the translation of the matrix, in place.
//
// - m: the matrix to change.
// - t: the offset on x, y and z.

// Adds `t` to the translation column of a `Matrix4` and returns the result; given a pointer it changes the matrix. The move is in the output space (after the matrix's own transform), so it equals `make_translation_matrix4(t) * m`.
//
// ```jai
// m := make_scale_matrix4(xyz(2, 2, 2));
// moved := translate(m, xyz(5, 0, 0));
// assert(transform_point(moved, xyz(1, 1, 1)) == xyz(7, 2, 2));
// ```
// Sources: [@grouflon/yae-jai, camera.jai:56], [@autols/autolib, physics.jai:628], [@sehgel/jai_snake, main.jai:1182]
translate :: (m: *Matrix4, t: Vector3) {
    m.* = translate(m.*, t);
}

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
rotate :: (m: Matrix3, q: Quaternion) -> Matrix3 {
    return multiply(m, rotation_matrix(Matrix3, q));
}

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
rotate :: (m: Matrix4, q: Quaternion) -> Matrix4 {
    return multiply(m, rotation_matrix(Matrix4, q));
}

// A matrix whose upper-left 3x3 has the given vectors as its rows. The rest is the identity.
//
// - xprime: the first row.
// - yprime: the second row.
// - zprime: the third row.
// - T: the matrix type to make.

// A matrix whose first three rows are the vectors `xprime`, `yprime`, `zprime` (the rest as in the identity). The type defaults to `Matrix4`; pass `Matrix3` as the last argument for that. Multiplying a point by it takes the point's components along those three directions.
//
// ```jai
// m := make_matrix_from_rows(xyz(0, 1, 0), xyz(1, 0, 0), xyz(0, 0, 1));
// assert(m * xyzw(1, 2, 3, 1) == xyzw(2, 1, 3, 1));
// ```
// Sources: [@superjustin5000/tools_jai, fbx.jai:637], [@tracemyers/big-mango, src/camera.jai:45], [@dirthutgames/emberborn-voxel, src/entities/camera.jai:99]
make_matrix_from_rows :: (xprime: Vector3, yprime: Vector3, zprime: Vector3, $T := Matrix4) -> T {
    r := identity_of(T);
    r._11 = xprime.x;
    r._12 = xprime.y;
    r._13 = xprime.z;
    r._21 = yprime.x;
    r._22 = yprime.y;
    r._23 = yprime.z;
    r._31 = zprime.x;
    r._32 = zprime.y;
    r._33 = zprime.z;

    return r;
}

// A matrix whose upper-left 3x3 has the given vectors as its columns. The rest is the identity.
//
// - xprime: the first column.
// - yprime: the second column.
// - zprime: the third column.
// - T: the matrix type to make.

// A matrix whose first three columns are `xprime`, `yprime`, `zprime`: it sends the x, y and z axes to those vectors. The type defaults to `Matrix4`; pass `Matrix3` as the last argument for that.
//
// ```jai
// m := make_matrix_from_columns(xyz(0, 1, 0), xyz(1, 0, 0), xyz(0, 0, 1));
// assert(m * xyzw(1, 0, 0, 1) == xyzw(0, 1, 0, 1));
// ```
// Sources: [@breush/lava-jai, modules/Chamber/linear-algebra/mat.jai:264], [@carterhall/ender, mesh.jai:163], [@ostef/gizmo, math.jai:90]
make_matrix_from_columns :: (xprime: Vector3, yprime: Vector3, zprime: Vector3, $T := Matrix4) -> T {
    return make_matrix_from_rows(xyz(xprime.x, yprime.x, zprime.x), xyz(xprime.y, yprime.y, zprime.y), xyz(xprime.z, yprime.z, zprime.z), T);
}

// A view matrix for a camera at `viewpoint` looking at `look_at`.
//
// - viewpoint: where the camera is.
// - look_at: the point it looks at.
// - reference_up_vector: roughly which way is up. Must not be parallel to the view direction.
// - x_is_forward: true makes the camera look down the x axis, false down the negative z axis.

// A view matrix for a camera at `viewpoint` looking at `look_at`, with `reference_up_vector` fixing the roll. It maps world positions into camera space, where the camera sits at the origin. `look_at` must not equal `viewpoint`, and the up vector must not be parallel to the view direction (the result is NaN or garbage).
//
// `x_is_forward` (default true) picks the camera axes. With it the camera looks along +x, with +z up and -y to the right. With `x_is_forward = false` it looks along -z, with +y up and +x to the right: the usual OpenGL view space, which is what `make_projection_matrix` and `make_frustum_matrix` expect.
//
// ```jai
// view := make_look_at_matrix(xyz(0, 0, 5), xyz(0, 0, 0), xyz(0, 1, 0), x_is_forward = false);
// p := transform_point(view, xyz(0, 0, 0));
// assert(abs(p.x) < 0.0001 && abs(p.y) < 0.0001 && abs(p.z + 5) < 0.0001); // 5 units in front (-z)
// ```
// Sources: [@irvingwash/mechjet, modules/Renderer/renderer.jai:876], [@4iwen/voxerra, engine/renderer/camera.jai:37], [@irvingwash/jai_gltf, examples/textured_opengl_model/src/main.jai:135]
make_look_at_matrix :: (viewpoint: Vector3, look_at: Vector3, reference_up_vector: Vector3, $x_is_forward := true) -> Matrix4 {
    f := unit_vector(look_at - viewpoint);
    side := unit_vector(cross(f, reference_up_vector));
    up := cross(side, f);
    r: Matrix4;

    #if x_is_forward r = make_matrix_from_rows(f, -side, up);
    else r = make_matrix_from_rows(side, up, -f);
    r._14 = -dot(r.v[0].xyz, viewpoint);
    r._24 = -dot(r.v[1].xyz, viewpoint);
    r._34 = -dot(r.v[2].xyz, viewpoint);

    return r;
}

// An orthographic projection for the box between the six planes.
//
// - left: the left plane.
// - right: the right plane.
// - bottom: the bottom plane.
// - top: the top plane.
// - near: distance to the near plane.
// - far: distance to the far plane.
// - depth_range_01: true maps depth to `0..1`, false to `-1..1`.

// An orthographic projection of the box `left..right`, `bottom..top`, `near..far` (distances in front of the camera, which looks along -z) into clip space. The depth range maps to -1..1, or 0..1 with `depth_range_01 = true`. Right-handed; no divide by zero check, so equal bounds give infinities.
//
// ```jai
// m := orthographic_projection_matrix(-2, 2, -1, 1, 1, 11);
// p := m * xyzw(2, 1, -1, 1); // right, top, near
// assert(abs(p.x - 1) < 0.0001 && abs(p.y - 1) < 0.0001 && abs(p.z + 1) < 0.0001);
// ```
// Sources: [@grouflon/yae-jai, camera.jai:37], [@autols/autolib, imgui_sdl_gl.jai:84], [@xyaman/breakout, modules/UI/renderer.jai:131]
orthographic_projection_matrix :: (left: float, right: float, bottom: float, top: float, near: float, far: float, depth_range_01 := false) -> Matrix4 {
    r := Matrix4_Identity;
    r._11 = 2 / (right - left);
    r._22 = 2 / (top - bottom);
    r._14 = -(right + left) / (right - left);
    r._24 = -(top + bottom) / (top - bottom);

    if depth_range_01 {
        r._33 = -1 / (far - near);
        r._34 = -near / (far - near);
    } else {
        r._33 = -2 / (far - near);
        r._34 = -(far + near) / (far - near);
    }

    return r;
}

// A perspective projection from the rectangle on the near plane.
//
// - l: left edge of the near rectangle.
// - r: right edge of the near rectangle.
// - b: bottom edge of the near rectangle.
// - t: top edge of the near rectangle.
// - n: distance to the near plane.
// - f: distance to the far plane.
// - depth_range_01: true maps depth to `0..1`, false to `-1..1`.

// A perspective projection from the frustum with its near plane at distance `n` spanning `l..r` by `b..t`, and its far plane at `f`. The camera looks along -z, clip depth is -1..1 (0..1 with `depth_range_01 = true`), and after multiplying a `Vector4` you divide by `w` to get normalized coordinates. `n` and `f` must be positive and `n != f`.
//
// ```jai
// m := make_frustum_matrix(-1, 1, -1, 1, 1, 10);
// p := m * xyzw(0, 0, -1, 1); // on the near plane
// assert(abs(p.z / p.w + 1) < 0.0001);
// p = m * xyzw(0, 0, -10, 1); // on the far plane
// assert(abs(p.z / p.w - 1) < 0.0001);
// ```
// Sources: [@dstasio/vulkan_sandbox, source/main.jai:384]
make_frustum_matrix :: (l: float, r: float, b: float, t: float, n: float, f: float, depth_range_01 := false) -> Matrix4 {
    m: Matrix4;
    m._11 = 2 * n / (r - l);
    m._22 = 2 * n / (t - b);
    m._13 = (r + l) / (r - l);
    m._23 = (t + b) / (t - b);
    m._43 = -1;

    if depth_range_01 {
        m._33 = -f / (f - n);
        m._34 = -f * n / (f - n);
    } else {
        m._33 = -(f + n) / (f - n);
        m._34 = -2 * f * n / (f - n);
    }

    return m;
}

// A perspective projection from a field of view.
//
// - fov_vertical: the vertical field of view in radians.
// - aspect_ratio_horizontal_over_vertical: width divided by height.
// - z_near: distance to the near plane.
// - z_far: distance to the far plane.
// - x_offset: shifts the view centre horizontally.
// - y_offset: shifts the view centre vertically.
// - depth_range_01: true maps depth to `0..1`, false to `-1..1`.

// A symmetric perspective projection from a vertical field of view in radians, the aspect ratio (width over height), and the near and far distances. Right-handed, camera looks along -z, clip depth -1..1 (0..1 with `depth_range_01 = true`). `x_offset` and `y_offset` shear the frustum for jittering or off-center views. The field of view must be in (0, pi) and `z_near` and `z_far` positive and different.
//
// ```jai
// m := make_projection_matrix(PI / 2, 1.0, 1, 100);
// p := m * xyzw(0, 0, -1, 1);
// assert(abs(p.x) < 0.0001 && abs(p.w - 1) < 0.0001);
// p = m * xyzw(1, 1, -1, 1); // a point at 45 degrees lands at the edge of clip space
// assert(abs(p.x / p.w - 1) < 0.0001 && abs(p.y / p.w - 1) < 0.0001);
// ```
// Sources: [@jblow-stream-2025-03-28-late-night-overhead-map-club, 0:04:04], [@4iwen/voxerra, engine/renderer/camera.jai:46], [@carterhall/ender, main.jai:261]
make_projection_matrix :: (fov_vertical: float, aspect_ratio_horizontal_over_vertical: float, z_near: float, z_far: float, x_offset: float = 0.0, y_offset: float = 0.0, depth_range_01 := false) -> Matrix4 {
    t := z_near * tan(fov_vertical / 2);
    r := t * aspect_ratio_horizontal_over_vertical;
    m := make_frustum_matrix(-r, r, -t, t, z_near, z_far, depth_range_01);
    m._13 += x_offset;
    m._23 += y_offset;

    return m;
}

// The linear interpolation `a + (b - a) * t`: `a` at `t = 0`, `b` at `t = 1`. `t` is not clamped, so values outside [0, 1] extrapolate. Works on `float`, `float64`, vectors, `Matrix3` (element by element) and quaternions (a plain component interpolation that is not normalized; see `nlerp` and `slerp`).
//
// ```jai
// assert(lerp(10.0, 20.0, 0.25) == 12.5);
// assert(lerp(10.0, 20.0, 2.0) == 30);
// assert(lerp(xyz(0, 0, 0), xyz(2, 4, 6), 0.5) == xyz(1, 2, 3));
// ```
// Sources: [@4iwen/raytracing, main.jai:32], [@jai-toolbox/math, module.jai:28], [@arjenwitteveen/jai-midi, examples/keys.jai:166]
lerp :: (a: Matrix3, b: Matrix3, t: float) -> Matrix3 {
    r: Matrix3;
    for i: 0..8 r.floats[i] = lerp(a.floats[i], b.floats[i], t);
    return r;
} @UseResult

// The transpose of the adjugate: its rows are the cross products of the other two rows.
//
// - m: the matrix.

// The matrix of cofactors of a `Matrix3`: its rows are the cross products of the other two rows. Dividing its transpose by the determinant gives the inverse.
//
// ```jai
// m := Matrix3.{ 2, 0, 0, 0, 3, 0, 0, 0, 4 };
// assert(adjoint_transpose(m) == Matrix3.{ 12, 0, 0, 0, 8, 0, 0, 0, 6 });
// ```
// Sources: [@irvingwash/mechjet, modules/Renderer/renderer.jai:282]
adjoint_transpose :: (m: Matrix3) -> Matrix3 {
    return make_matrix_from_rows(cross(m.v[1], m.v[2]), cross(m.v[2], m.v[0]), cross(m.v[0], m.v[1]), Matrix3);
}

// The inverse, or false and the input back when there is none.
//
// - a: the matrix.
// - epsilon: a determinant closer to 0 than this counts as having no inverse.

// The inverse of a matrix, returned as `(success, result)`.
//
// - `Matrix3`: from the determinant. Fails when the determinant is within `epsilon` (default 0.001) of zero, which is an absolute limit, so a valid matrix with small entries can be reported as not invertible; lower `epsilon` for those. On failure `result` is the input.
// - `Matrix4`: by Gaussian elimination with row pivoting. Fails only when a pivot is exactly zero. On failure `result` is the identity.
//
// ```jai
// ok, inv := inverse(Matrix3.{ 2, 0, 0, 0, 4, 0, 0, 0, 5 });
// assert(ok && inv._11 == 0.5 && inv._22 == 0.25 && inv._33 == 0.2);
//
// ok4, inv4 := inverse(Matrix4.{});
// assert(!ok4 && inv4 == Matrix4_Identity);
// ```
// Sources: [@grouflon/yae-jai, camera.jai:58], [@superjustin5000/tools_jai, fbx.jai:968], [@carterhall/ender, main.jai:245]
inverse :: (a: Matrix3, epsilon: float = 0.001) -> (success: bool, result: Matrix3) {
    co := adjoint_transpose(a);
    d := dot(a.v[0], co.v[0]);

    if d > -epsilon && d < epsilon return false, a;

    r := transpose(co);
    for *x: r.floats x.* /= d;

    return true, r;
}

// The inverse, or false and the identity when there is none.
//
// - m: the matrix.

// The inverse of a matrix, returned as `(success, result)`.
//
// - `Matrix3`: from the determinant. Fails when the determinant is within `epsilon` (default 0.001) of zero, which is an absolute limit, so a valid matrix with small entries can be reported as not invertible; lower `epsilon` for those. On failure `result` is the input.
// - `Matrix4`: by Gaussian elimination with row pivoting. Fails only when a pivot is exactly zero. On failure `result` is the identity.
//
// ```jai
// ok, inv := inverse(Matrix3.{ 2, 0, 0, 0, 4, 0, 0, 0, 5 });
// assert(ok && inv._11 == 0.5 && inv._22 == 0.25 && inv._33 == 0.2);
//
// ok4, inv4 := inverse(Matrix4.{});
// assert(!ok4 && inv4 == Matrix4_Identity);
// ```
// Sources: [@grouflon/yae-jai, camera.jai:58], [@superjustin5000/tools_jai, fbx.jai:968], [@carterhall/ender, main.jai:245]
inverse :: (m: Matrix4) -> (success: bool, result: Matrix4) {
    return gauss_jordan_inverse4(m);
}

// The determinant.
//
// - m: the matrix.

// The determinant of a `Matrix4`, by cofactor expansion along the first row, as a `float`. Zero means the matrix is not invertible; the sign tells whether it flips handedness.
//
// ```jai
// assert(determinant(Matrix4_Identity) == 1);
// assert(determinant(make_scale_matrix4(xyz(2, 3, 4))) == 24);
// assert(determinant(make_scale_matrix4(xyz(-1, 1, 1))) == -1);
// ```
// Sources: [@grouflon/yae-jai, math/math.jai:187], [@tackwin/ground, Algebra.jai:555], [@kujukuju/jaimath, module.jai:93]
determinant :: (m: Matrix4) -> float {
    d: float = 0;

    for j: 0..3 {
        term := m.coef[0][j] * minor4(m, 0, j);
        if (j & 1) == 0 d += term;
        else d -= term;
    }

    return d;
}

// The inverse from the adjugate and determinant. False and the identity when there is none.
//
// - m: the matrix.
// - epsilon: a determinant with a smaller magnitude counts as having no inverse.

// Inverts a `Matrix4` through its adjugate and determinant, returning `(success, result)`. Fails when `abs(determinant)` is below `epsilon` (default 0.0001, an absolute limit), giving the identity as `result`. Less robust than `inverse` for badly scaled matrices.
//
// ```jai
// ok, inv := inverse_lengyel(make_scale_matrix4(xyz(2, 4, 8)));
// assert(ok && inv._11 == 0.5 && inv._22 == 0.25 && inv._33 == 0.125);
// ```
// Sources: [@jblow-stream-2025-07-14-compiler-game-programming, 3:26:26]
inverse_lengyel :: (m: Matrix4, epsilon: float = 0.0001) -> (success: bool, result: Matrix4) {
    d := determinant(m);
    if abs(d) < epsilon return false, Matrix4_Identity;

    r := cofactor_transpose4(m);
    for *x: r.floats x.* /= d;

    return true, r;
}

// Reflects each of the matrix's row vectors `M.v[i]` in place.
//
// - M: the matrix to change.
// - u: the reflector: a vector of length square root of 2.

// Multiplies the matrix pointed to by the reflection `I - u u^T` from the right, in place: every row vector `v[i]` becomes `v[i] - u * dot(v[i], u)`. `u` should have length square root of 2.
//
// ```jai
// m := Matrix3_Identity;
// reflect_cols(*m, xyz(1, 1, 0));
// assert(m * xyz(1, 0, 0) == xyz(0, -1, 0));
// ```
// Sources: [@jblow-stream-2021-07-02-making-thing, 0:58:18]
reflect_cols :: (M: *Matrix3, u: Vector3) {
    for i: 0..2 M.v[i] -= u * dot(M.v[i], u);
}

// Reflects each column of the matrix in place.
//
// - M: the matrix to change.
// - u: the reflector: a vector of length square root of 2.

// Multiplies the matrix pointed to by the reflection `I - u u^T` from the left, in place: the same reflection as `reflect_cols` applied to the columns instead of the rows (it transposes, reflects and transposes back).
//
// ```jai
// m := Matrix3_Identity;
// reflect_rows(*m, xyz(1, 1, 0));
// assert(m * xyz(1, 0, 0) == xyz(0, -1, 0));
// ```
// Sources: [@jblow-stream-2021-07-02-making-thing, 0:58:02]
reflect_rows :: (M: *Matrix3, u: Vector3) {
    r := transpose(M.*);
    reflect_cols(*r, u);
    M.* = transpose(r);
}

// Splits the matrix into an orthogonal `Q` and a symmetric `S` with `M = Q * S`, and also
// returns the determinant of `M`.
//
// - M: the matrix to split.

// Splits a `Matrix3` into `Q * S` (the polar decomposition), returned as `(Q, S, det)`: `Q` is an orthogonal matrix (a rotation, or a rotation with a flip when the determinant is negative), `S` is symmetric positive semi-definite (the stretch), and `det` is the determinant of the input. A singular input is allowed: the missing directions of `Q` are filled in so it stays orthogonal. Computed by rotating the columns against each other at `float64` precision, so `Q` stays orthogonal for flat input too and `Q * S` matches the input to about 1e-6 of its largest stretch.
//
// ```jai
// m := Matrix3.{ 0, -2, 0, 3, 0, 0, 0, 0, 1 };
// q, s, det := polar_decomp(m);
// assert(abs(det - 6) < 0.0001);
// back := q * s;
// for 0..8 assert(abs(back.floats[it] - m.floats[it]) < 0.0001);
// ```
// Sources: [@jblow-stream-2022-07-31-value-go-brrrrrrr, 0:45:50], [@jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai, 3:39:08], [@ostef/linalg, matrix.jai:987]
polar_decomp :: (M: Matrix3) -> (Q: Matrix3, S: Matrix3, det: float) {
    // Turn pairs of columns of `M` until all three are at right angles: `M * V = W`, where `V` is a
    // rotation, the lengths of the columns of `W` are the stretches and their directions are `U`.
    // `M^T M` is never formed: squaring loses the small stretches.
    RIGHT_ANGLE_EPSILON :: 1.0e-15;
    NO_DIRECTION_EPSILON :: 1.0e-12;

    w: [3][3] float64;
    v: [3][3] float64;

    for i: 0..2 {
        v[i][i] = 1;
        for row: 0..2 w[i][row] = M.coef[row][i];
    }

    for sweep: 0..31 {
        turned := false;

        for p: 0..1 for q : p + 1..2 {
            alpha := column_dot(w[p], w[p]);
            beta := column_dot(w[q], w[q]);
            gamma := column_dot(w[p], w[q]);

            if gamma == 0 || abs(gamma) <= RIGHT_ANGLE_EPSILON * sqrt(alpha * beta) continue;

            zeta := (beta - alpha) / (2 * gamma);
            tangent := 1 / (abs(zeta) + sqrt(1 + zeta * zeta));

            if zeta < 0 tangent = -tangent;

            cs := 1 / sqrt(1 + tangent * tangent);
            sn := cs * tangent;

            turn_columns(*w[p], *w[q], cs, sn);
            turn_columns(*v[p], *v[q], cs, sn);
            turned = true;
        }

        if !turned break;
    }

    stretch: [3] float64;
    for i: 0..2 stretch[i] = sqrt(column_dot(w[i], w[i]));

    order := int.[0, 1, 2];

    for i: 1..2 {
        k := i;

        while k > 0 && stretch[order[k]] > stretch[order[k - 1]] {
            order[k], order[k - 1] = order[k - 1], order[k];
            k -= 1;
        }
    }

    // Make `U` orthonormal from the largest stretch down. A column too short to have a direction
    // takes the coordinate axis furthest from the ones before it.
    u: [3][3] float64;

    for n: 0..2 {
        i := order[n];
        column := w[i];
        length := stretch[i];

        if length <= NO_DIRECTION_EPSILON * stretch[order[0]] {
            length = 0;

            for axis: 0..2 {
                candidate: [3] float64;
                candidate[axis] = 1;
                for 0..n - 1 remove_along(*candidate, u[order[it]]);

                candidate_length := sqrt(column_dot(candidate, candidate));

                if candidate_length > length {
                    length = candidate_length;
                    column = candidate;
                }
            }
        } else {
            for 0..n - 1 remove_along(*column, u[order[it]]);
            length = sqrt(column_dot(column, column));
        }

        for row: 0..2 u[i][row] = column[row] / length;
    }

    for row: 0..2 {
        for col: 0..2 {
            turned: float64;
            stretched: float64;

            for k: 0..2 {
                turned += u[k][row] * v[k][col];
                stretched += v[k][row] * v[k][col] * stretch[k];
            }

            Q.coef[row][col] = cast(float) turned;
            S.coef[row][col] = cast(float) stretched;
        }
    }

    // `S` is symmetric by definition, whatever order the sum above rounded in.
    S.coef[1][0] = S.coef[0][1];
    S.coef[2][0] = S.coef[0][2];
    S.coef[2][1] = S.coef[1][2];
    det = dot(M.v[0], cross(M.v[1], M.v[2]));

    return Q, S, det;
}

#scope_file

column_dot :: inline (a: [3] float64, b: [3] float64) -> float64 {
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

// Rotates the pair of columns by the angle with cosine `cs` and sine `sn`.
turn_columns :: (a: *[3] float64, b: *[3] float64, cs: float64, sn: float64) {
    for 0..2 {
        x := a.*[it];
        y := b.*[it];

        a.*[it] = cs * x - sn * y;
        b.*[it] = sn * x + cs * y;
    }
}

// Takes from `column` its part along the unit column `unit`.
remove_along :: (column: *[3] float64, unit: [3] float64) {
    along := column_dot(column.*, unit);

    for 0..2 column.*[it] -= unit[it] * along;
}

#scope_export

// The same as [multiply]: applies `m` to the column vector `v`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (m: Matrix4, v: Vector4) -> Vector4 {
    return multiply(m, v);
}

// The same as [multiply]: applies `m` to the column vector `v`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (m: Matrix4x3, v: Vector4) -> Vector3 {
    return multiply(m, v);
}

// The same as [multiply]: applies `m` to the column vector `v`.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (m: Matrix3, v: Vector3) -> Vector3 {
    return multiply(m, v);
}

// The same as [multiply]: the matrix product, where `b` applies first.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Matrix4, b: Matrix4) -> Matrix4 #no_alias {
    return multiply(a, b);
}

// The same as [multiply]: the matrix product, where `b` applies first.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Matrix4x3, b: Matrix4x3) -> Matrix4x3 {
    return multiply(a, b);
}

// The same as [multiply]: the matrix product, where `b` applies first.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Matrix4, b: Matrix4x3) -> Matrix4 {
    return multiply(a, b);
}

// The same as [multiply]: the matrix product, where `b` applies first.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Matrix4x3, b: Matrix4) -> Matrix4 {
    return multiply(a, b);
}

// The same as [multiply]: the matrix product, where `b` applies first.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Matrix4, b: Matrix3) -> Matrix4 {
    return multiply(a, b);
}

// The same as [multiply]: the matrix product, where `b` applies first.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Matrix3, b: Matrix3) -> Matrix3 {
    return multiply(a, b);
}

// The same as [multiply]: the matrix product, where `b` applies first.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: Matrix2, b: Matrix2) -> Matrix2 {
    return multiply(a, b);
}

// Multiplies every element of `a` by `t`. The factor can come first.
// Sources: [@mimhufford/adventofcode, 2025/08.jai:30], [@4iwen/raytracing, main.jai:78], [@jai-toolbox/math, axis_aligned_bounding_box.jai:103]
operator * :: (a: $T/interface AnyMatrix, t: float) -> T #symmetric {
    result := a;
    for *value: result.floats value.* *= t;
    return result;
}

// Adds `a` and `b` element by element.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:207], [@4iwen/raytracing, main.jai:24], [@jai-toolbox/math, axis_aligned_bounding_box.jai:121]
operator + :: (a: $T/interface AnyMatrix, b: T) -> T {
    result := a;
    for *value, index: result.floats value.* += b.floats[index];
    return result;
}

// Subtracts `b` from `a` element by element.
// Sources: [@mimhufford/adventofcode, 2021/19.jai:124], [@4iwen/raytracing, main.jai:7], [@jai-toolbox/math, axis_aligned_bounding_box.jai:29]
operator - :: (a: $T/interface AnyMatrix, b: T) -> T {
    result := a;
    for *value, index: result.floats value.* -= b.floats[index];
    return result;
}

#scope_file

make_affine4 :: (m: Matrix4x3) -> Matrix4 {
    r := make_matrix4(m);
    r._14 = m._14;
    r._24 = m._24;
    r._34 = m._34;

    return r;
}

// The cofactors of `m` transposed: entry `(i, j)` is the minor that leaves out row `j` and column `i`, negated when
// `i + j` is odd.
cofactor_transpose4 :: (m: Matrix4) -> Matrix4 {
    r: Matrix4;

    for i: 0..3 for j : 0..3 {
        cofactor := minor4(m, j, i);

        r.coef[i][j] = ifx ((i + j) & 1) != 0 then -cofactor else cofactor;
    }

    return r;
}

// The inverse by Gauss-Jordan elimination with partial pivoting; `false` and the identity when a pivot is zero.
gauss_jordan_inverse4 :: (m: Matrix4) -> (success: bool, result: Matrix4) {
    left := m;
    right := Matrix4_Identity;

    for column: 0..3 {
        best := column;

        for row: column..3 if abs(left.coef[row][column]) > abs(left.coef[best][column]) best = row;

        if left.coef[best][column] == 0 return false, Matrix4_Identity;

        if best != column {
            swap(*left.v[column], *left.v[best]);
            swap(*right.v[column], *right.v[best]);
        }

        pivot := left.coef[column][column];

        for k: 0..3 {
            left.coef[column][k] /= pivot;
            right.coef[column][k] /= pivot;
        }

        for row: 0..3 if row != column {
            factor := left.coef[row][column];

            for k: 0..3 {
                left.coef[row][k] -= factor * left.coef[column][k];
                right.coef[row][k] -= factor * right.coef[column][k];
            }
        }
    }

    return true, right;
}

minor4 :: (m: Matrix4, row: int, col: int) -> float {
    a: Matrix3;
    ii := 0;

    for i: 0..3 if i != row {
        jj := 0;

        for j: 0..3 if j != col {
            a.coef[ii][jj] = m.coef[i][j];
            jj += 1;
        }

        ii += 1;
    }

    return dot(a.v[0], cross(a.v[1], a.v[2]));
}
