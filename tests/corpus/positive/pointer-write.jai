set :: (p: *int) { p.* += 9; }
program_result :: () -> int { x := 6; set(*x); q: *int = null; if q != null return 1; return x; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
