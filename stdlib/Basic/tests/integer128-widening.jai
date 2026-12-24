// Ours: `to_s128` of a 128-bit integer keeps both halves.
#import "Basic";

main :: () {
    two_to_64: s128 = 1;
    two_to_64 <<= 64;

    wide := to_s128(two_to_64);

    assert(wide.low == 0 && wide.high == 1);
    wide = to_s128(-two_to_64);
    assert(wide.low == 0 && wide.high == -1);
    print("ok\n");
}

//= stdout
//| ok
