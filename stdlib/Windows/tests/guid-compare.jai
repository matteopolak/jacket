// test: only(.WINDOWS)
// GUIDs compare by value, and a pointer to one compares with a GUID.
#import "Basic";
W :: #import "Windows";

main :: () {
    a := W.GUID_DEVINTERFACE_HID;
    b := a;

    assert(a == b && !(a == W.XBOX_GUID), "GUIDs are equal when all their bytes are");
    assert(*a == b && b == *a, "a pointer to a GUID compares with a GUID");

    b.Data4[7] += 1;
    assert(!(a == b), "one differing byte makes them unequal");
}

//= exit 0
