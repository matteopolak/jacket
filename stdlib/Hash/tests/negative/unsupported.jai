// test: compile_fail
H :: #import "Hash";

Thing :: struct {
    value: int;
}

main :: () {
    H.get_hash(Thing.{ 1 });
}

//= stderr
//| unsupported.jai:9:5: error[call-no-overload-matches-arguments]: no overload of `get_hash` matches these arguments among 3 overloads
//|         H.get_hash(Thing.{ 1 });
//|         ^^^^^^^^^^^^^^^^^^^^^^^
//| $STDLIB/Hash/hash.jai: note: #modify rejected the arguments to `get_hash`: get_hash requires an integer, boolean, enum, pointer, or float
//|     get_hash :: (x: $T, h := HASH_INIT) -> u32 #modify {
//|     ^^^^^^^^
//| $STDLIB/Hash/hash.jai: note: this overload does not take them: expected an array, found Thing
//|     get_hash :: (array: [] $T, h := HASH_INIT) -> u32 {
//|     ^^^^^^^^
//|
