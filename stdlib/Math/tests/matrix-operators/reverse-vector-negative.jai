// test: compile_fail
#import "Math";

main :: () {
    result := Vector2.{ 3, 5 } * Matrix2_Identity;
}

//= stderr
//| reverse-vector-negative.jai:5:15: error[call-no-operator]: no `operator *` for `Vector2` and `Matrix2` among 24 overloads
//|         result := Vector2.{ 3, 5 } * Matrix2_Identity;
//|                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
