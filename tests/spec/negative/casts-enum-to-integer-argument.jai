// An enum value is not accepted where an integer is expected.
#import "Basic";

Action_Icon :: enum u32 {
    OPEN;
    CLOSE;
}

takes :: (value: u32) -> u32 {
    return value;
}

main :: () {
    print("%\n", takes(Action_Icon.CLOSE));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "in call to `takes`: argument of type `Action_Icon` does not match parameter type `u32`"
