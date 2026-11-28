using,only(scale) S :: #import,file "support/scaled.jai"(Factor = 3);
program_result :: () -> int { return scale(4) + S.scale(1); }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
