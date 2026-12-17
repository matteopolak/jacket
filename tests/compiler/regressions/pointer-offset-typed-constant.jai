// Ours: a pointer takes a constant offset of any integer type, as it takes a variable of that type.
#import "Basic";

OFFSET_U64 :: cast(u64) 16;
OFFSET_U8 :: cast(u8) 2;
OFFSET_S32 :: cast(s32) 3;

main :: () {
    buffer: [64] u8;
    base := buffer.data;
    count: u64 = 4;

    assert(base + count - base == 4);
    assert(base + OFFSET_U64 - base == 16);
    assert(base + OFFSET_U64 + count - base == 20);
    assert(base + OFFSET_U8 + OFFSET_S32 - base == 5);
    assert((base + 20) - OFFSET_U8 - base == 18);

    cursor := base;
    cursor += OFFSET_U64;
    assert(cursor - base == 16);
    print("ok\n");
}
