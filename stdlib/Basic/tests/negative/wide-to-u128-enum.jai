// test: compile_fail
#import "Basic";

Choice :: enum {
    FIRST;
}

main :: () {
    value := to_u128(Choice.FIRST);
    print("%", value);
}

//= stderr
//| wide-to-u128-enum.jai:9:14: error[call-mismatch]: in call to `to_u128`: #modify rejected the arguments to `to_u128`: to_u128 requires a built-in unsigned integer type
//|         value := to_u128(Choice.FIRST);
//|                  ^^^^^^^^^^^^^^^^^^^^^
//| $STDLIB/Basic/integer128.jai:242:12: note: `to_u128` is declared here
//|     to_u128 :: (a: $T) -> U128 #modify {
//|                ^^^^^^^^^^^^^^^^^^^^^^^^^
//|
