// A C `long double` printed in the shortest mode takes the fewest digits that read back as it,
// like every other float: on x86-64 that is the x87 format, where one tenth printed as
// 0.100000000000000000001.
#import "Basic";

Long_Double :: #jaic_type long_double;

shortest :: (x: Long_Double) -> string {
    return tprint("%", formatFloat(x, mode = .SHORTEST));
}

main :: () {
    one: Long_Double = 1;

    assert(shortest(one / 10) == "0.1", "printed %", shortest(one / 10));
    assert(shortest(one / 10 * 3) == "0.3", "printed %", shortest(one / 10 * 3));
    assert(shortest(one * 25 / 10) == "2.5", "printed %", shortest(one * 25 / 10));
    assert(shortest(-one / 8) == "-0.125", "printed %", shortest(-one / 8));
    assert(shortest(one * 1024) == "1024", "printed %", shortest(one * 1024));

    print("ok\n");
}

// test.required_cpu: "x64"
// test.required_os: ["linux", "macos"]
// Ours: how jaic's backends print and convert the x87 long double
