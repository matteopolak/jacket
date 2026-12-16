// A `#compiler` procedure stands for a routine built into the compiler; one the compiler lacks cannot run.
#import "Basic";

my_routine :: (x: int) -> int #compiler;

#run my_routine(3);

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "unsupported compiler operation `my_routine`"
