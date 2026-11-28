state := 2;
compute :: () -> int { defer state += 5; return state; }
program_result :: () -> int { captured := compute(); return captured + state; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
