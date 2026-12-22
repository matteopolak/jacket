// A local of an enclosing procedure is not reachable; the note points at its declaration.
#import "Basic";

main :: () {
    total := 1;
    show :: () { print("%\n", total); }
    show();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`total` is declared here"
