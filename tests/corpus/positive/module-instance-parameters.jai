A :: #import,file "support/scaled.jai"(Factor=3);
B :: #import,file "support/scaled.jai"(Factor=5);
program_result :: () -> int { return A.scale(4) + B.scale(2); }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
