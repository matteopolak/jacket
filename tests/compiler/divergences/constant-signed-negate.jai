// A folded signed constant is a signed value, so negating it works: -14 >> 29 is -1 for s32
// (a right shift keeps the sign), and rotating an s64 can give a negative s64.

#import "Basic";

main :: () {
    shifted :: (cast(s32) -14) >> 29; // -1
    negated :: -((cast(s32) -14) >> 29); // 1
    rotated :: (cast(s64) 6638173433047017733) <<< 1; // the top bit comes round: negative
    negated_rotation :: -((cast(s64) 6638173433047017733) <<< 1);

    print("shifted %, negated %, rotated %, negated %\n", shifted, negated, rotated, negated_rotation);
    assert(shifted == -1);
    assert(negated == 1);
    assert(rotated == -5170397207615516150);
    assert(negated_rotation == 5170397207615516150);
    print("ok\n");
}
