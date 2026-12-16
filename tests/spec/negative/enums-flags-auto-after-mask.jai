#import "Basic";

Bits :: enum_flags {
    MASK :: 3;
    NEXT;
}

main :: () {
    print("%\n", Bits.NEXT);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "the previous flag value 3 is not a single flag, so the next one cannot be assigned automatically"
