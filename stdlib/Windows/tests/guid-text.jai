// test: only(.WINDOWS)
// `uid` reads a GUID from its registry text, at compile time and at run time.
#import "Basic";
W :: #import "Windows";

FONTS :: #run W.uid("FD228CB7-AE11-4AE3-864C-16F3910AB8FE");

main :: () {
    expected := W.GUID.{ 0xfd228cb7, 0xae11, 0x4ae3, .[0x86, 0x4c, 0x16, 0xf3, 0x91, 0x0a, 0xb8, 0xfe] };

    assert(FONTS == expected, "a constant GUID read at compile time");
    assert(W.uid("{4d1e55b2-f16f-11cf-88cb-001111000030}") == W.GUID_DEVINTERFACE_HID, "braces and lower case are accepted");
}

//= exit 0
