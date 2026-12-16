// Only structs are dereferenced implicitly: a pointer to an integer is not an integer.
#import "Basic";

take :: (x: int) -> int {
    return x;
}

main :: () {
    v := 3;
    p := *v;
    take(p);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "does not match parameter type"
