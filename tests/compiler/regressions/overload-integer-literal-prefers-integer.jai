// An integer literal argument picks the integer overload over the float one, as it picks `s64` over
// `float` for `kind(7)`, whichever order the overloads are declared in.
#import "Basic";

kind :: (value: float) -> string {
    return "float";
}

kind :: (value: u32) -> string {
    return "u32";
}

other :: (value: u32) -> string {
    return "u32";
}

other :: (value: float64) -> string {
    return "float64";
}

third :: (value: float) -> string {
    return "float";
}

third :: (value: u8, scale := 1.0) -> string {
    return "u8";
}

main :: () {
    print("% % % % %\n", kind(0x60a5fa), other(7), third(3), kind(1.5), other(2.5));
    assert(kind(0x60a5fa) == "u32");
    assert(other(7) == "u32");
    assert(third(3) == "u8");
    assert(kind(1.5) == "float");
    assert(other(2.5) == "float64");
}
// Cites: [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 0:32:55], [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 0:18:36]
