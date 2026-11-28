pair :: () -> (int, int) { return 8, 11; }
program_result :: () -> int { a, b := pair(); return a+b; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
