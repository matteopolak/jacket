// Ours: narrow integers cross to C widened, where the C ABI has the caller do it
#import "Basic";

narrow :: #library "libnarrow";

read_u8 :: (x: u8) -> s32 #foreign narrow;
read_s8 :: (x: s8) -> s32 #foreign narrow;
read_u16 :: (x: u16) -> s32 #foreign narrow;
read_s16 :: (x: s16) -> s32 #foreign narrow;
read_bool :: (x: bool) -> s32 #foreign narrow;
sum_varargs :: (count: s32, args: ..Any) -> s32 #foreign narrow;
call_u8 :: (f: *void, x: s32) -> s32 #foreign narrow;
call_s8 :: (f: *void, x: s32) -> s32 #foreign narrow;

low_byte :: (x: s32) -> u8 #c_call {
    return cast,trunc(u8) x;
}

low_signed_byte :: (x: s32) -> s8 #c_call {
    return cast,trunc(s8) x;
}

big: s64 = 0x1234_5678_9ABC_DEF1;

main :: () {
    a := cast,trunc(u8) big;
    b := cast,trunc(s8) big;
    c := cast,trunc(u16) big;
    d := cast,trunc(s16) big;

    print("% % % % %\n", read_u8(a), read_s8(b), read_u16(c), read_s16(d), read_bool(big != 0));

    through := read_s8;

    print("% %\n", through(b), sum_varargs(4, a, b, c, d));
    print("% %\n", call_u8(xx low_byte, 0x1F1), call_s8(xx low_signed_byte, 0x1F1));
}
