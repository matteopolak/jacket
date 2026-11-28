sum :: (n: int) -> int { if n <= 0 return 0; return n + sum(n-1); }
program_result :: () -> int { return sum(6); }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
