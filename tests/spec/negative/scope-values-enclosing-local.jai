#import "Basic";

// A scope kept in a constant reaches the locals of its procedure only from that procedure's own
// code, not from a nested procedure.
read :: (where: Scope) -> int #expand {
    return where.value;
}

main :: () {
    value := 1;
    here :: #scope_current;

    nested :: () {
        print("%\n", read(here));
    }

    nested();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot access local `value` of an enclosing procedure"
