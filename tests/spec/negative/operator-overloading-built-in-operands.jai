// An overload is looked up only for a type of the program's own, so one on two integers has no use.
operator + :: (a: int, b: int) -> int {
    return 100;
}

main :: () {
    x := 1;
    y := x + 1;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`operator +` on `s64` and `s64` is never called"
