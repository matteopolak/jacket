Inner :: struct { number: int; }
Outer :: struct { using inner: Inner; }
program_result :: () -> int { item: Outer; item.number = 31; return item.inner.number; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
