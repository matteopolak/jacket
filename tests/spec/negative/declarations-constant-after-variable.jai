// A constant cannot take the name of a variable of the same scope.
#import "Basic";

main :: () {
    f := 5;
    f :: 3;
    print("%\n", f);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`f` is already declared in this scope"
