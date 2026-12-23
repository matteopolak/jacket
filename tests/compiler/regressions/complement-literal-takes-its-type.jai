// Ours: `~` of a literal sets all the bits of the type it is used with, named or not, and is
// the `s64` -1 where nothing gives a type.
#import "Basic";

ALL :: ~0;
NOT_THREE :: ~3;

signed :: (x: s32) -> s32 {
    return x;
}

unsigned :: (x: u32) -> u32 {
    return x;
}

wide :: (x: u64) -> u64 {
    return x;
}

small :: (x: u8) -> u8 {
    return x;
}

main :: () {
    assert(signed(~0) == -1 && signed(ALL) == -1 && signed(NOT_THREE) == -4);
    assert(unsigned(~0) == 0xffff_ffff && unsigned(ALL) == 0xffff_ffff);
    assert(unsigned(NOT_THREE) == 0xffff_fffc);
    assert(wide(~0) == 0xffff_ffff_ffff_ffff && wide(ALL) == 0xffff_ffff_ffff_ffff);
    assert(small(~0) == 255 && small(~3) == 252);

    a := ~0;

    assert(type_of(a) == s64 && a == -1);
    assert(type_of(~0) == s64 && type_of(ALL) == s64);

    b: u8 = ~0;
    c: s8 = ~1;
    d: u64 = ~0;
    e: u16 = NOT_THREE;

    assert(b == 255 && c == -2 && d == 0xffff_ffff_ffff_ffff && e == 0xfffc);

    // An operator widens to `s64`, as beside `-4`.
    i: s32 = 13;

    assert(type_of(i & ~3) == s64 && (i & ~3) == 12);
    x: u32 = 0xff;

    assert((x & ~3) == 0xfc && type_of(x & ~3) == s64);
    minus: s32 = -1;

    assert(minus == ~0 && minus == ALL && ~0 == minus);

    wide_one: s64 = ALL;
    narrow_one: u8 = ALL;

    assert(wide_one == -1 && narrow_one == 255);
    y: u32 = 0xffff_ffff;

    assert(y == ~0 && y == ALL);

    K :: cast(u32) 0xffff_ffff;

    #assert K == ~0;
    #assert (K & ~0xf) == 0xffff_fff0;
    #assert cast(u32) ~0 == 0xffff_ffff;

    U: u32 : ~0;

    print("% % % %\n", unsigned(~0), U, cast(u16) ~0, ~0);
}
//= stdout 4294967295 4294967295 65535 -1
