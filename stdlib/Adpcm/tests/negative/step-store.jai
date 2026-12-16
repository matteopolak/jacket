// test: compile_fail
// Reviewed Adpcm.step_table is an immutable typed constant.
A :: #import "Adpcm";

main :: () {
    A.step_table[0] = 0;
}

//= stderr
//| step-store.jai:6:5: error[cannot-assign-constant]: cannot assign into the constant `A.step_table`
//|         A.step_table[0] = 0;
//|         ^^^^^^^^^^^^^^^
//|
