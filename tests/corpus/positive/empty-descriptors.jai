program_result :: () -> int { a: []int; b: [..]int; text: string; return 14+a.count+b.count+b.allocated+text.count; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
