Math :: #import "Math";

Circle :: struct {
    using Math;

    radius: float;
}

main :: () {
    _ := Circle.PI;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`Circle` has no constant or member named `PI`"
// Ours: a module's names are not members of a struct that uses it
