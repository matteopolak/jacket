// A shift count and a cast to `bool` read the whole value they are given.
// Ours: that jaic agrees with itself on shifts, casts and negation.
#import "Basic";

shifts :: () {
    byte: u8 = 1;
    wide: u16 = 1;
    large := 256;
    larger := 65536 + 1;
    seven := 7;

    assert(byte << large == 0 && byte << 8 == 0 && byte << seven == 128);
    assert(byte >> large == 0 && wide << larger == 0 && wide << seven == 128);
}

HALF :: cast(bool) 0.5;

casts :: () {
    half := 0.5;
    literal: bool = xx 0.25;

    assert(cast(bool) 0.5 && cast(bool) half && cast(bool) 256.0 && literal && HALF);
    assert(!cast(bool) 0.0);
}

LOWEST :: cast(s8) -128;
NEGATED :: -LOWEST;

negations :: () {
    lowest: s8 = -128;
    wider: s16 = -LOWEST;

    assert(NEGATED == -128 && !(NEGATED > 0) && NEGATED == -lowest && wider == -128);
}

Id :: #type,distinct u32;

rotations :: () {
    x: u8 = 0b1000_0001;
    n := 9;
    constant :: (cast(u8) 0b1000_0001) <<< 9;

    assert((x <<< n) == 3);
    assert(constant == 3);
    assert((x >>> n) == 0b1100_0000);
}

array_casts :: () {
    ids: [3] Id;

    ids[2] = xx 5;
    numbers := cast([] u32) ids;

    assert(numbers.count == 3 && numbers[2] == 5);
}

main :: () {
    rotations();
    array_casts();
    negations();
    shifts();
    casts();
    print("ok\n");
}
