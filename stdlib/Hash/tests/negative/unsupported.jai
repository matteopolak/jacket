// test: compile_fail
H :: #import "Hash";

Thing :: struct {
    value: int;
}

main :: () {
    H.get_hash(Thing.{ 1 });
}

//= stderr
//| unsupported.jai:9:5: error[call-no-overload-matches-arguments]: no overload of `get_hash` matches these arguments
//|         H.get_hash(Thing.{ 1 });
//|         ^^^^^^^^^^^^^^^^^^^^^^^
//| ../../hash.jai:136:13: note: argument of type `Thing` does not match parameter type `string`
//|     get_hash :: (s: string, h := HASH_INIT) -> u32 {
//|                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| ../../hash.jai:147:13: note: expected an array, found Thing
//|     get_hash :: (array: [] $T, h := HASH_INIT) -> u32 {
//|                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| ../../hash.jai:158:13: note: #modify rejected the arguments to `get_hash`: get_hash requires an integer, boolean, enum, pointer, or float
//|     get_hash :: (x: $T, h := HASH_INIT) -> u32 #modify {
//|                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
