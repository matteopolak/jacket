update :: (s: []int) { s[1] = 17; }
program_result :: () -> int { a: [2]int = .[3, 4]; update(a); return a[0]+a[1]; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
