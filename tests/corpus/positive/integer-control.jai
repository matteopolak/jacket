square :: (x: int) -> int { return x*x; }
program_result :: () -> int { sum := 0; for n: 1..4 { sum += square(n); } return sum; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
