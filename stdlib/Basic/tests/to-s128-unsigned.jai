// Ours: `to_s128` of a `u64` keeps its value, top bit set or not.
#import "Basic";

main :: () {
    largest: u64 = 0xffff_ffff_ffff_ffff;
    wide := to_s128(largest);

    assert(wide.low == largest && wide.high == 0);
    wide = to_s128(cast(u8) 200);
    assert(wide.low == 200 && wide.high == 0);
    wide = to_s128(cast(s64) -1);
    assert(wide.low == largest && wide.high == -1);
    print("ok\n");
}

//= stdout
//| ok
