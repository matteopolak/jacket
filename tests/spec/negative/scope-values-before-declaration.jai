#import "Basic";

// A name is found in a scope only once it is declared where the lookup happens.
read :: (caller := #scope_caller) -> int #expand {
    return caller.later;
}

main :: () {
    print("%\n", read());
    later := 7;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`later` is not declared in the given `Scope` or any scope enclosing it"
