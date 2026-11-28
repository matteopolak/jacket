#add_context number: int = 40;
bump :: () { context.number += 2; }
program_result :: () -> int { bump(); return context.number; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
