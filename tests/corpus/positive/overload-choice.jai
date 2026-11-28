select :: (x: int) -> int { return x+2; }
select :: (x: bool) -> int { if x return 19; return 3; }
program_result :: () -> int { return select(true) + select(5); }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
