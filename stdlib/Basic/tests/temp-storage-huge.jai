// Ours: a temporary-storage request near the largest `s64` returns null and leaves the storage usable.
#import "Basic";

main :: () {
    first := cast(*u8) talloc(100);
    largest: s64 = 0x7fff_ffff_ffff_ffff;

    for n: s64.[largest, largest - 30, largest - 60, largest - 4096] {
        assert(talloc(n) == null);
        assert(temporary_allocator_proc(.RESIZE, n, 100, first, null) == null);
    }

    next := cast(*u8) talloc(16);

    assert(next >= first + 100);
    print("ok\n");
}

//= stdout
//| ok
