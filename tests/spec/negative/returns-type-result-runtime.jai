// A procedure whose result is a type names a variable's type only when it runs at compile time.
#import "Basic";

pick_type :: (flag: bool) -> Type {
    return ifx flag then int else float;
}

main :: () {
    value: pick_type(true);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type must be known at compile time"
