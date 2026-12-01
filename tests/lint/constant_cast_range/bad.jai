#import "Basic";

main :: () {
    a: u16 = cast,trunc(u8) (cast(s32) (-8));
    b: u64 = cast,no_check(u32) (cast(s8) (-19));
    c := cast(s64) (-9223372036854775808);
    print("% % %\n", a, b, c);
}
