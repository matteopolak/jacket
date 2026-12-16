// test: compile_fail
// Original scalar probe reclassified: the reviewed __reg contract requires a SIMD operand.
#import "Basic";

increment :: (r: __reg) #expand {
    #asm { add r, 1; }
}

main :: () {
    value: u64 = 11;
    increment(value);
    assert(value == 12);
}

//= stderr
//| register-scalar.jai:11:15: error[call-mismatch]: in call to `increment`: expected an #asm register operand, not a scalar or memory value
//|         increment(value);
//|                   ^^^^^
//| register-scalar.jai:5:14: note: `increment` is declared here
//|     increment :: (r: __reg) #expand {
//|                  ^^^^^^^^^^^^^^^^^^
//|
