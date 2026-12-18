// test: compile_fail
A :: #import "Atomics";

main :: () {
    value: u8;
    A.atomic_bit_test_and_set(*value, 0);
}

//= stderr
//| $STDLIB/Atomics/atomics.jai:130:5: error[static-assert]: #assert failed: atomic bit test requires a 2-, 4-, or 8-byte target
//|         #assert size_of(T) == 2 || size_of(T) == 4 || size_of(T) == 8, "atomic bit test requires a 2-, 4-, or 8-byte target";
//|         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| atomic-byte-bit.jai:6:5: note: `atomic_bit_test_and_set` is instantiated here with `T = u8`
//|         A.atomic_bit_test_and_set(*value, 0);
//|         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
