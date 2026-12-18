// test: compile_fail
#import "Basic";

main :: () {
    value := to_s128(S128.{});
    print("%", value);
}

//= stderr
//| wide-to-s128-s128.jai:5:14: error[call-mismatch]: in call to `to_s128`: #modify rejected the arguments to `to_s128`: to_s128 requires a reflected integer type
//|         value := to_s128(S128.{});
//|                  ^^^^^^^^^^^^^^^^
//| $STDLIB/Basic/integer128.jai:255:12: note: `to_s128` is declared here
//|     to_s128 :: (a: $T) -> S128 #modify {
//|                ^^^^^^^^^^^^^^^^^^^^^^^^^
//|
