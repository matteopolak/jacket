// test: compile_fail
#import "Basic";

Identifier :: #type,distinct u64;

main :: () {
    value := to_u128(cast(Identifier) 1);
    print("%", value);
}

//= stderr
//| wide-to-u128-distinct.jai:7:14: error[call-mismatch]: in call to `to_u128`: #modify rejected the arguments to `to_u128`: to_u128 requires a built-in unsigned integer type
//|         value := to_u128(cast(Identifier) 1);
//|                  ^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| $STDLIB/Basic/integer128.jai:242:12: note: `to_u128` is declared here
//|     to_u128 :: (a: $T) -> U128 #modify {
//|                ^^^^^^^^^^^^^^^^^^^^^^^^^
//|
