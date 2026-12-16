// `push_context` takes a block, or `,defer_pop` to hold the context to the end of the enclosing block.
#import "Basic";

main :: () {
    copy := context;
    push_context copy;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`push_context` takes a block"
