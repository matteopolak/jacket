// A procedure that requires a compile-time argument (`$N`) cannot be given a runtime value.
#import "Basic";

sized :: ($N: int) -> int {
    storage: [N] u8;
    return storage.count;
}

main :: () {
    n := 4;
    print("%\n", sized(n));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "argument for `$N` must be a compile-time constant"
