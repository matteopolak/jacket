Pair :: struct { a: s32; b: s32; }
program_result :: () -> int { return size_of(Pair); }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
