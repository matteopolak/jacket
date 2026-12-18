// test: compile_fail
R :: #import "RadixSort";

main :: () {
    sorter: R.RadixSort;
    input: [2] s32 = .[-1, 1];
    R.sort(*sorter, input);
}

//= stderr
//| radix-signed-input.jai:7:5: error[call-no-overload-matches-arguments]: no overload of `sort` matches these arguments among 6 overloads
//|         R.sort(*sorter, input);
//|         ^^^^^^^^^^^^^^^^^^^^^^
//| $STDLIB/RadixSort/radixsort.jai:64:9: note: this overload takes 3 arguments, one more than the 2 given
//|     sort :: (radix: *RadixSort, input: *u32, count: u32) {
//|             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| $STDLIB/RadixSort/radixsort.jai:86:9: note: this overload takes 3 arguments, one more than the 2 given
//|     sort :: (radix: *RadixSort, input: *u64, count: u32) {
//|             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| $STDLIB/RadixSort/radixsort.jai:108:9: note: this overload takes 3 arguments, one more than the 2 given
//|     sort :: (radix: *RadixSort, input: *float, count: u32) {
//|             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
