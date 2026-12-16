// test: compile_fail
// Reviewed Unicode.firstByteMark is an immutable typed constant.
U :: #import "Unicode";

main :: () {
    U.firstByteMark[2] = 0;
}

//= stderr
//| first-byte-store.jai:6:5: error[cannot-assign-constant]: cannot assign into the constant `U.firstByteMark`
//|         U.firstByteMark[2] = 0;
//|         ^^^^^^^^^^^^^^^^^^
//|
