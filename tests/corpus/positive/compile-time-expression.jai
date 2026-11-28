triple :: (n: int) -> int { return n*3; }
program_result :: () -> int { return #run triple(7); }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
