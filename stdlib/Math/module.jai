// Vectors, quaternions, matrices, planes and the scalar math functions they build on.
//
// Conventions, used throughout:
// - Vectors, quaternions and matrices hold `float` (32-bit) components. A quaternion stores `x, y, z` (the vector part) and `w` (the scalar part); `Quaternion.{}` is the identity rotation.
// - Coordinate systems are right-handed and angles are in radians, counter-clockwise looking down the axis towards the origin.
// - Matrices are stored row-major: `_rc` is row `r`, column `c`, `v[r]` is row `r` as a vector and `coef[r][c]` and `floats[r * columns + c]` index the same storage. Vectors are columns, so `m * v` transforms `v`, and `a * b` applies `b` first. A transform's translation sits in the last column (`_14`, `_24`, `_34`).
// - Vector operators `+ - * /` and `==` work component by component, `vector * float` scales, and `float / vector` divides the scalar by each component. Quaternion `*` is the Hamilton product; matrix `*` is the matrix product, and `+`, `-` and `* float` are element-wise.
// - Float edge cases follow IEEE 754: NaN compares unequal to everything, so `==` on a vector holding a NaN is false.
//
// ```jai
// a := xyz(1, 2, 3);
// b := xyz(4, 5, 6);
// assert(a + b == xyz(5, 7, 9));
// assert(dot(a, b) == 32);
// assert(cross(xyz(1, 0, 0), xyz(0, 1, 0)) == xyz(0, 0, 1));
// assert(length(xyz(3, 4, 0)) == 5);
//
// m := make_translation_matrix4(xyz(10, 0, 0));
// assert(transform_point(m, xyz(1, 2, 3)) == xyz(11, 2, 3));
// ```

// The same procedure as `dot_product`.
//
// ```jai
// assert(dot(xyz(1, 2, 3), xyz(4, 5, 6)) == 32);
// ```
// Sources: [@4iwen/raytracing, main.jai:8], [@jai-toolbox/math, module.jai:181], [@colinbellino/sokol-jai, examples/math.jai:34]
dot :: dot_product;

#load "math.jai";

#scope_file
