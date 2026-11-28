Bits :: union { first: u32; second: u32; }
program_result :: () -> int { bits: Bits; bits.first = 27; return cast(int) bits.second; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
