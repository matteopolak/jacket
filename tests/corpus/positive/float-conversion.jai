program_result :: () -> int { x: float64 = 5.5; y: float32 = 2.0; return cast(int) (x * cast(float64) y); }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
