#import "Basic";

later :: (caller := #scope_caller) #expand {
    inner :: () {
        print("%\n", caller.value);
    }

    inner();
}

main :: () {
    value := 3;
    later();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot access local `value` of an enclosing procedure"
