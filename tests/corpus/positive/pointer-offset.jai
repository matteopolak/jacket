program_result :: () -> int { a: [3]int = .[4, 7, 10]; p := *a[0]; (p+1).* = 13; return a[1] + (p+2).*; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
