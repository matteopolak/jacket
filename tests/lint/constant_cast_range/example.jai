#import "Basic";

main :: () {
    low_byte := cast,trunc(u8) (cast(s32) -8);

    print("%\n", low_byte);
}
