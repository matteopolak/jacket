// test: compile_fail
#import "Basic";
X :: #import "Xar";
#import "Xar";

main :: () {
    array: X.Xar(s64, 2, 3);
    for < value: array assert(value >= 0);
}

//= stderr
//| reverse.jai:8:5: error[static-assert]: #assert failed: reverse Xar iteration is unsupported
//|         for < value: array assert(value >= 0);
//|         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| $STDLIB/Xar/xar.jai:84:5: note: in the expansion of `for_expansion`: `(flags & .REVERSE) == 0` is false
//|         #assert (flags & .REVERSE) == 0, "reverse Xar iteration is unsupported";
//|         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
