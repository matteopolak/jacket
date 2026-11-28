twice :: (x: $T) -> T { return x+x; }
program_result :: () -> int { return twice(9); }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
