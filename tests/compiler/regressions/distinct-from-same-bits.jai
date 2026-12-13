// `#from` lists types whose values a distinct type takes as its own bits, with no conversion:
// values, typed constants, pointers and arrays of them.
#import "Basic";

Size :: #type,isa s32 #from(s32, u32);

take :: (n: Size) -> s32 {
    return n;
}

take_count :: (counts: *Size) -> s32 {
    counts.* = 9;
    return 0;
}

total :: (sizes: [] Size) -> s32 {
    sum: s32;
    for sizes sum += it;
    return sum;
}

pick :: (n: Size) -> int {
    return 1;
}

pick :: (n: u32) -> int {
    return 2;
}

main :: () {
    signed: s32 = 3;
    unsigned: u32 = 4;

    assert(take(signed) == 3, "a value of the base is taken as it is");
    assert(take(unsigned) == 4, "a value of a listed type is taken as it is");
    assert(take(5) == 5, "a literal converts as to any distinct integer");

    BIG :: cast(u32) 0x8000_0001;

    assert(take(BIG) == -0x7fff_ffff, "a typed constant keeps its bits");
    big: u32 = 0xffff_ffff;

    assert(take(big) == -1, "a value keeps its bits");

    count: u32;

    take_count(*count);
    assert(count == 9, "a pointer to a listed type is a pointer to the type");
    signed_count: s32;

    take_count(*signed_count);
    assert(signed_count == 9, "and so is a pointer to the base");

    counts := u32.[1, 2, 3];

    assert(total(counts) == 6, "an array of a listed type is an array of the type");

    assert(pick(unsigned) == 2, "an overload that takes the listed type itself still wins");
    assert(pick(signed) == 1, "and the base picks the distinct type");

    n: Size = unsigned;
    back: s32 = n;

    assert(back == 4, "`isa` still converts back to the base");
    #assert Size != s32 && Size != u32;

    print("ok\n");
}
