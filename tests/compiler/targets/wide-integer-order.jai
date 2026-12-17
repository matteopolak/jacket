// 128-bit integer arithmetic gives the same values in either byte order, and keeps the
// target's word order in memory.
#import "Basic";

main :: () {
    one: s128 = 1;
    shifted := one << 70;
    big: s128 = 0x1_0000_0000;
    product := big * big * 3;
    quotient := product / 3;
    words := cast(*u64) *shifted;

    print("% %\n", shifted == (cast(s128) 0x40) << 64, product == (cast(s128) 3) << 64);
    print("% %\n", quotient == (cast(s128) 1) << 64, (-shifted) >> 70 == -1);
    print("% %\n", words[0], words[1]);
}
// Ours: jaic's big-endian targets
