// A constant compares by its value: `cast(s8) 0xff` is -1, so it equals -1.

#import "Basic";
#import "Math";

K :: cast(s8) 0xff; // prints as -1

main :: () {
    y: s32 = S32_MIN;
    r1 := K == -1;
    r2 := cast(s8) 0xff == -1;
    r3 := cast(s32) 0xFFFF_FFFF == -1;
    r4 := S32_MIN == -2147483648;
    r5 := y == -2147483648; // the same comparison on a variable

    print("K = % (want -1)\n", K);
    print("K == -1: % (want true)\n", r1);
    print("cast(s8) 0xff == -1: % (want true)\n", r2);
    print("cast(s32) 0xFFFF_FFFF == -1: % (want true)\n", r3);
    print("S32_MIN == -2147483648: % (want true)\n", r4);
    print("y == -2147483648: % (want true)\n", r5);
    assert(r1);
    assert(r2);
    assert(r3);
    assert(r4);
    assert(r5);
    print("ok\n");
}
