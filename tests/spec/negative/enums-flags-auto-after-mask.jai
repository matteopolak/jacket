#import "Basic";

Bits :: enum_flags {
    MASK :: 3;
    NEXT;
}

main :: () {
    print("%\n", Bits.NEXT);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "give this member an explicit value, such as `:: 4`"
