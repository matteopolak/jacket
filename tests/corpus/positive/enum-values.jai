Colour :: enum { Red; Green; Blue; }
program_result :: () -> int { colour: Colour = .Blue; return cast(int) colour + 9; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
