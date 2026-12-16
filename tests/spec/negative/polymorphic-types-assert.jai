// An `#assert` in a polymorphic body rejects the types it does not allow.
#import "Basic";

only_int :: (a: $T) -> int {
    #assert T == int;
    return 1;
}

main :: () {
    only_int("s");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "#assert failed"
