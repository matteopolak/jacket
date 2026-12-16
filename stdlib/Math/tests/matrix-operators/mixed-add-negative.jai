// test: compile_fail
#import "Math";

main :: () {
    result := Matrix2_Identity + Matrix3_Identity;
}

//= stderr
//| mixed-add-negative.jai:5:15: error[call-no-operator]: no `operator +` for `Matrix2` and `Matrix3` among 5 overloads
//|         result := Matrix2_Identity + Matrix3_Identity;
//|                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
