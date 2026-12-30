// test: compile_fail
// Ours: how the bit procedures refuse a type whose bits are not a number of their own
#import "Bit_Operations";

main :: () {
    bit_scan_forward(1.5);
}

//= stderr
//| float-bit-scan-forward.jai:6:5: error[call-mismatch]: in call to `bit_scan_forward`: #modify rejected the arguments to `bit_scan_forward`: bit_scan_forward requires an integer or an enum
//|         bit_scan_forward(1.5);
//|         ^^^^^^^^^^^^^^^^^^^^^
//| $STDLIB/Bit_Operations/bits.jai: note: `bit_scan_forward` is declared here
//|     bit_scan_forward :: (input: $T) -> s32 #expand #modify {
//|     ^^^^^^^^^^^^^^^^
//|
