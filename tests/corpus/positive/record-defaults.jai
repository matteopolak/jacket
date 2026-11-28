Pair :: struct { left: int = 4; right: int; }
program_result :: () -> int { p: Pair = .{right=8}; p.left += 3; return p.left + p.right; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
