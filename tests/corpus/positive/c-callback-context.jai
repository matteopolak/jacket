#add_context number: int = 42;
bridge :: () -> int #c_call { push_context { return context.number; } }
program_result :: () -> int { return bridge(); }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
