// test: compile_fail
// Ours: how the bit procedures refuse a type whose bits are not a number of their own
#import "Bit_Operations";

main :: () {
    popcount(1.5);
}

//= stderr
//| float-popcount.jai:6:5: error[call-mismatch]: in call to `popcount`: #modify rejected the arguments to `popcount`: popcount requires an integer or an enum
//|         popcount(1.5);
//|         ^^^^^^^^^^^^^
//| $STDLIB/Bit_Operations/bits.jai: note: `popcount` is declared here
//|     popcount :: (value: $T) -> s32 #expand #modify {
//|     ^^^^^^^^
//|
