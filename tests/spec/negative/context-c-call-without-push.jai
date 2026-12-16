// A `#c_call` procedure has no context until it pushes one.
#import "Basic";

callback :: () -> u32 #c_call {
    return context.thread_index;
}

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "`context` is not available here"
