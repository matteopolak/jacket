// test: compile_fail
#import "Hash";

Payload :: struct {
    value: u64;
}

Wrapped :: #type,isa Payload;

main :: () {
    key: Wrapped;
    get_hash(key);
}

//= stderr
//| hash-struct-variant-negative.jai:12:5: error[call-no-overload-matches-arguments]: no overload of `get_hash` matches these arguments
//|         get_hash(key);
//|         ^^^^^^^^^^^^^
//| $STDLIB/Hash/hash.jai:136:13: note: argument of type `Wrapped` does not match parameter type `string`
//|     get_hash :: (s: string, h := HASH_INIT) -> u32 {
//|                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| $STDLIB/Hash/hash.jai:147:13: note: expected an array, found Wrapped
//|     get_hash :: (array: [] $T, h := HASH_INIT) -> u32 {
//|                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| $STDLIB/Hash/hash.jai:158:13: note: #modify rejected the arguments to `get_hash`: get_hash requires an integer, boolean, enum, pointer, or float
//|     get_hash :: (x: $T, h := HASH_INIT) -> u32 #modify {
//|                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
