// A global literal cannot read a variable.

V :: struct {
    x: int;
}

start := 1;
current := V.{x = start};

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "`start` is a variable"
