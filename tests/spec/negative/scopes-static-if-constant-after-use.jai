// The same holds for a constant a `#if` in a body declares.
#import "Basic";

K :: 7;

main :: () {
    print("%\n", K);
    #if true {
        K :: 5;
    }
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`K` already means the outer declaration in this block"
