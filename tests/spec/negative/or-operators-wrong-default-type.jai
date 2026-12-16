// The macro keeps type checking intact: the default must fit the call's first return type.
#import "Basic";

or_else :: (call: Code, default: $T) -> T #expand {
    value, ok := #insert call;

    if !ok return default;

    return value;
}

parse :: (text: string) -> int, bool {
    return 0, text == "7";
}

main :: () {
    n: int = or_else(parse("x"), "none");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch"
