f :: (n: int) -> int { return n; }
program_result :: () -> int { return f(absent=3); }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
