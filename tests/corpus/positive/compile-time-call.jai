triple :: (n: int) -> int { return n*3; }
answer :: #run triple(7);
program_result :: () -> int { return answer; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
