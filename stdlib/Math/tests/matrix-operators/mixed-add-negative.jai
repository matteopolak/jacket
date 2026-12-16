// test: compile_fail
#import "Math";

main :: () {
    result := Matrix2_Identity + Matrix3_Identity;
}

//= stderr
//| mixed-add-negative.jai:5:15: error[call-no-operator]: no `operator +` for `Matrix2` and `Matrix3`
//|         result := Matrix2_Identity + Matrix3_Identity;
//|                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| ../../math_vectors.jai:123:15: note: `operator +` is declared here
//|     operator + :: (a: Vector2, b: Vector2) -> Vector2 {
//|                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| ../../math_vectors.jai:396:15: note: `operator +` is declared here
//|     operator + :: (a: Vector3, b: Vector3) -> Vector3 {
//|                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| ../../math_vectors.jai:691:15: note: `operator +` is declared here
//|     operator + :: (a: Vector4, b: Vector4) -> Vector4 {
//|                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| note: and 2 more `operator +` overloads
//|
