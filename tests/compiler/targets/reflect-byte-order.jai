// `Reflect` writes a note's integers and enums in the program's byte order.
Reflect :: #import "Extensions/Reflect";
#import "Basic";

Color :: enum u16 {
    RED;
    GREEN;
    BLUE;
}

Sides :: enum_flags u32 {
    LEFT;
    RIGHT;
}

Widths :: struct {
    a: u8;
    b: s16;
    c: s32;
    d: u64;
    color: Color;
    sides: Sides;
}

main :: () {
    v := Reflect.read_note(.["Widths(a=1, b=-2, c=300, d=70000, color=BLUE, sides(RIGHT))"], Widths,, temp).value;

    print("% % % % % %\n", v.a, v.b, v.c, v.d, v.color, cast(u32) v.sides);
}
// Ours: jaic's big-endian targets
