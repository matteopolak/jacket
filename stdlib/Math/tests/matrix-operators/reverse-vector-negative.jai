// test: compile_fail
#import "Math";

main :: () {
    result := Vector2.{ 3, 5 } * Matrix2_Identity;
}

//= stderr
//| reverse-vector-negative.jai:5:15: error[call-no-operator]: no `operator *` for `Vector2` and `Matrix2`
//|         result := Vector2.{ 3, 5 } * Matrix2_Identity;
//|                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| ../../math_vectors.jai:135:15: note: `operator *` is declared here
//|     operator * :: (a: Vector2, k: float) -> Vector2 #symmetric {
//|                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| ../../math_vectors.jai:147:15: note: `operator *` is declared here
//|     operator * :: (a: Vector2, b: Vector2) -> Vector2 {
//|                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| ../../math_vectors.jai:408:15: note: `operator *` is declared here
//|     operator * :: (a: Vector3, b: float) -> Vector3 {
//|                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| note: and 21 more `operator *` overloads
//|
