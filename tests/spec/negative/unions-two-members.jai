#import "Basic";

Bits :: union {
    i: s32;
    f: float;
}

main :: () {
    b := Bits.{ i = 1, f = 2 };
}
