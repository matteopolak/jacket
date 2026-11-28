calls := 0;
bump :: () -> bool { calls += 1; return true; }
program_result :: () -> int { if false && bump() return 1; if true || bump() return calls + 12; return 2; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
