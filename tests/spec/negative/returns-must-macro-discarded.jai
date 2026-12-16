// The compiler checks #must on the result of a macro expansion too.
#import "Basic";

bump :: (x: int) -> int #must #expand {
    return x + 2;
}

main :: () {
    bump(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "the result of `bump` is marked #must and cannot be discarded"
