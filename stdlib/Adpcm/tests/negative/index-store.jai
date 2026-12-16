// test: compile_fail
// Reviewed Adpcm.index_table is an immutable typed constant.
A :: #import "Adpcm";

main :: () {
    A.index_table[0] = 0;
}

//= stderr
//| index-store.jai:6:5: error[cannot-assign-constant]: cannot assign into the constant `A.index_table`
//|         A.index_table[0] = 0;
//|         ^^^^^^^^^^^^^^^^
//|
