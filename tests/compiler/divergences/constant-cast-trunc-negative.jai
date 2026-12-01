// `cast,trunc` keeps the low bits of its operand, so it can't fail a range check.

#import "Basic";

main :: () {
    a: u16 = cast,trunc(u8) (cast(s32) (-8)); // -8's low byte is 0xF8: 248
    print("a = %\n", a);
    assert(a == 248);
    print("ok\n");
}
