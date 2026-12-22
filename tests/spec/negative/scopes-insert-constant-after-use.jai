// The same holds for a constant an `#insert` statement declares.
#import "Basic";

K :: 7;

main :: () {
    print("%\n", K);
    #insert "K :: 5;";
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`K` already means the outer declaration in this block"
