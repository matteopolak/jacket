combine :: (left: int, right: int = 7) -> int { return left*2+right; }
program_result :: () -> int { return combine(right=5, left=4) + combine(3); }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
