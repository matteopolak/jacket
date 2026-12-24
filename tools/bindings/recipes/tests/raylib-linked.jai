// raylib carries copies of stb, and LZ4 of xxHash. One program links all four: the copies have names of their own.

#import "Basic";
Raylib :: #import "Extensions/Bindings/Raylib";
Stb :: #import "Extensions/Bindings/Stb";
LZ4 :: #import "Extensions/Bindings/LZ4";
XxHash :: #import "Extensions/Bindings/XxHash";

main :: () {
    assert(Raylib.ColorToInt(.{ 1, 2, 3, 4 }) == 0x01020304);
    // Perlin noise is zero where every coordinate is whole.
    assert(Stb.stb_perlin_noise3(1, 2, 3, 0, 0, 0) == 0);
    assert(LZ4.LZ4_versionNumber() > 0);
    assert(XxHash.XXH_versionNumber() > 0);
    print("ok\n");
}
