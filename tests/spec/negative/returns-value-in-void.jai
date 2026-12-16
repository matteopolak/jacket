#import "Basic";

no_results :: () {
    return 1;
}

main :: () {
    no_results();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "too many return values (procedure returns 0)"
