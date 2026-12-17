#import "Basic";

Number :: union {
    i: s64;
    f: float64;
}

shadows :: () -> s64 {
    x := 1;
    {
        x := 2;
        y := x + 1;
        x += y;
    }
    return x;
}

odd_values :: () -> s64 {
    a: Any = 42;
    b: Any = "text";
    t: Type = s64;
    bad: *s64 = cast(*s64) 16;
    u: Number;
    u.i = 7;
    big: u64 = 18446744073709551615;
    small: s8 = -5;
    f: float32 = 0.1;
    return 0;
}

A :: #run shadows();
B :: #run odd_values();

main :: () {}
