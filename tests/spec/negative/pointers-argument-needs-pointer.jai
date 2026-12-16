// A call must supply a pointer for a pointer parameter.
#import "Basic";

inc :: (p: *int) {
    p.* += 1;
}

main :: () {
    x := 1;
    inc(x);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "does not match parameter type"
