// Page: docs/spec/macros/macro-scope.md, "Repetition"; docs/spec/structs/structs.md, "Statements in
// a struct body". A macro used in a struct body is never run, so what only runs is refused.
#import "Basic";

counter := 0;
inner :: () #expand {
    counter = 2;
}

add :: () #expand {
    inner();
}

S :: struct { add(); }

main :: () {
    s: S;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a macro used in a struct body can only declare"
