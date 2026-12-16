// `context` is a keyword and cannot be a variable name.
#import "Basic";

main :: () {
    context := 5;
    print("%\n", context);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`context` is a keyword and cannot be declared"
