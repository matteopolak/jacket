#import "Basic";

main :: () {
    n: s32 = -8;
    a: u16 = cast,trunc(u8) n;
    b: u16 = cast,trunc(u8) 300;
    c: s64 = -9223372036854775808;
    d := cast(s64) 5;
    e := cast,trunc(s8) (-3);

    print("% % % % %\n", a, b, c, d, e);
}
