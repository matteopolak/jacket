// test: compile_fail
#import "Basic";

main :: () {
    clamp(true, false, true);
}

//= stderr
//| scalar-bool.jai:5:5: error[call-mismatch]: in call to `clamp`: #modify rejected the arguments to `clamp`: clamp requires a scalar type
//|         clamp(true, false, true);
//|         ^^^^^^^^^^^^^^^^^^^^^^^^
//| $STDLIB/Basic/scalar.jai:141:10: note: `clamp` is declared here
//|     clamp :: (x: $T, a: T, b: T) -> T #modify {
//|              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
