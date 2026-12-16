#import "Basic";

after :: () -> int {
    return 1;
    x := 2;
}

main :: () {
    after();
}

// test.warning_contains: "statements in block after `return` are never reached"
