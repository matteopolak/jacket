// A 64-bit Mach-O header is 32 bytes: the seven words of the 32-bit header plus a reserved word that
// keeps the load commands 8-byte aligned. The first load command starts right after it.

#import "Basic";
Formats :: #import "executable_formats";

main :: () {
    size_32 := size_of(Formats.mach_header);
    size_64 := size_of(Formats.mach_header_64);

    print("size_of(mach_header)    = % (want 28)\n", size_32);
    print("size_of(mach_header_64) = % (want 32)\n", size_64);
    assert(size_32 == 28);
    assert(size_64 == 32);
    print("ok\n");
}
