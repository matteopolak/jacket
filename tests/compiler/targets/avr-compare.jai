// Ours: strings and memory compared on an Arduino Uno, where the C `int` that `memcmp` returns has 16 bits.
#import "Basic";
Board :: #import "Extensions/Embedded/Boards/Arduino_Uno";

// Each comparison prints `.` when it is right and `x` when it is not.
check :: (ok: bool) {
    write_string(ifx ok then "." else "x");
}

// In RAM, so the compiler cannot fold the comparisons.
a: [4] u8 = .[1, 2, 3, 4];
b: [4] u8 = .[1, 2, 3, 4];

compare :: no_inline (n: s64) -> s16 {
    return memcmp(a.data, b.data, n);
}

equal :: no_inline () -> bool {
    return string.{ a.count, a.data } == string.{ b.count, b.data };
}

main :: () {
    check(equal());
    check(compare(4) == 0);
    b[3] = 9;
    check(!equal());
    check(compare(4) < 0);
    check(compare(3) == 0);
    b[3] = 1;
    check(compare(4) > 0);
    write_string("\n");
}

#program_export "jai_start"
reset :: () #c_call #no_context {
    Board.start(main);
}
