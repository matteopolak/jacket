program_result :: () -> int { text := "B\0C"; return text.count + cast(int) text[2] - 50; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
