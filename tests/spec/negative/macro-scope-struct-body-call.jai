// Page: docs/spec/macros/macro-scope.md, "Repetition".
// A macro used in a struct body adds members. Its body is never run, so a call in it is refused.
#import "Basic";

add_member :: () #expand {
    print("adding\n");
    `extra: int;
}

Record :: struct {
    add_member();
}

main :: () {
    record: Record;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a macro in a struct body cannot call procedures when the program runs"
