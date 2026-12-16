// A procedure that returns void cannot contain `or_return`: the macro has nothing to return.
#import "Basic";

or_return :: (call: Code) -> int #expand {
    value, ok := #insert call;

    if !ok return,invoker 0, false;

    return value;
}

parse :: (text: string) -> int, bool {
    return 0, text == "7";
}

run :: () {
    value := or_return(parse("7"));
}

main :: () {
    run();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "too many return values"
