// A bake needs constant arguments; a runtime value is rejected.
#import "Basic";

fill :: ($N: int, value: int) -> int {
    return N + value;
}

main :: () {
    n := 4;
    baked := #bake_arguments fill(N = n);
    print("%\n", baked(1));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot use local `n` in a compile-time expression: its value is only known at runtime"
