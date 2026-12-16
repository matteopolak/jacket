// test: compile_fail
R :: #import "RadixSort";

main :: () {
    sorter: R.RadixSort;
    input: [2] s32 = .[-1, 1];
    R.sort(*sorter, input);
}

//= stderr
//| radix-signed-input.jai:7:5: error[call-no-overload-matches-arguments]: no overload of `sort` matches these arguments
//|         R.sort(*sorter, input);
//|         ^^^^^^^^^^^^^^^^^^^^^^
//| ../../radixsort.jai:64:9: note: argument of type `[2] s32` does not match parameter type `*u32`
//|     sort :: (radix: *RadixSort, input: *u32, count: u32) {
//|             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| ../../radixsort.jai:86:9: note: argument of type `[2] s32` does not match parameter type `*u64`
//|     sort :: (radix: *RadixSort, input: *u64, count: u32) {
//|             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| ../../radixsort.jai:108:9: note: argument of type `[2] s32` does not match parameter type `*float32`
//|     sort :: (radix: *RadixSort, input: *float, count: u32) {
//|             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| ../../radixsort.jai:130:9: note: argument of type `[2] s32` does not match parameter type `[] u32`
//|     sort :: (radix: *RadixSort, input: [] u32) {
//|             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| ../../radixsort.jai:152:9: note: argument of type `[2] s32` does not match parameter type `[] u64`
//|     sort :: (radix: *RadixSort, input: [] u64) {
//|             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| ../../radixsort.jai:174:9: note: argument of type `[2] s32` does not match parameter type `[] float32`
//|     sort :: (radix: *RadixSort, input: [] float) {
//|             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
