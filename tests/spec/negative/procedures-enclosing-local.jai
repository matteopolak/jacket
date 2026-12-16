// A value that lives on another procedure's stack cannot be used: a nested procedure cannot
// reach a local of the procedure around it.
#import "Basic";

main :: () {
    x := 5;

    inner :: () -> int {
        return x;
    }

    print("%\n", inner());
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot access local `x` of an enclosing procedure"
