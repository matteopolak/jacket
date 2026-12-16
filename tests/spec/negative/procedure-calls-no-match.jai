// A call that matches no procedure is reported.
#import "Basic";

f :: (a: int) -> int {
    return a;
}

main :: () {
    g :: #procedure_of_call f("s");
    h := g;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "no procedure matches the arguments of this call"
