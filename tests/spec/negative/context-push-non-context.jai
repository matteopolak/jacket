// A pushed value must be a context.
#import "Basic";

main :: () {
    push_context 5 {
        print("inside\n");
    }
}

// test.mode: "check-fail"
// test.diagnostic_contains: "push_context needs a Context, found s64"
