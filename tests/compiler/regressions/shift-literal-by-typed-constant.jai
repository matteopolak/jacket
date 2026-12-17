// Ours: a literal shifted by a typed constant stays a literal, so the constant fits any integer type that holds its value.
#import "Basic";

BITS: s32 : 13;
MAX_HEIGHT: s32 : (1 << BITS) - 1;
MASK: u16 : (1 << BITS) - 1;
SMALL: u8 : 1 << cast(u64) 3;

main :: () {
    local: s32 = (1 << BITS) - 1;
    wide := (1 << BITS) - 1;

    assert(MAX_HEIGHT == 8191);
    assert(MASK == 8191);
    assert(SMALL == 8);
    assert(local == 8191);
    assert(wide == 8191);
    print("ok\n");
}
