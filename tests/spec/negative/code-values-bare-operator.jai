// A bare operator is not code: a code argument has to be a self-contained expression.
#import "Basic";

run :: (code: Code) #expand {
    #insert code;
}

main :: () {
    run(+);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected expression, found `)`"
