#import "Basic";

nothing :: () -> int #expand {
    local := 1;
}

main :: () {
    ran := false;

    if ran {
        value := nothing();
    }
}

// test.warning_contains: "not all control paths return a value"
