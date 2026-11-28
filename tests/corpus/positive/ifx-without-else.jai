f :: (x: bool) -> string { return ifx x then "s"; }
g :: (x: bool) -> s64 { return ifx x then 5; }
program_result :: () -> int { return f(true).count + f(false).count + g(true) + g(false); }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
