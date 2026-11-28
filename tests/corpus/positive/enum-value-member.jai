Flags :: enum_flags u8 { A; B; }
program_result :: () -> int { v: Flags = .B; return cast(int) v.A + cast(int) v.B; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
