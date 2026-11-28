SELECTED :: true;
#if SELECTED { chosen :: 13; } else { broken :: absent; }
program_result :: () -> int { return chosen; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
