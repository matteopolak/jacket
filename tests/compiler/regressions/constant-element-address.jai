// The address of an element or member of an aggregate constant points into the constant's static
// storage: it is the same on every call and stays valid after the procedure returns.
#import "Basic";

Entry :: struct {
    levels: u16;
    group: u8;
    bits: u8;
}

Pair :: struct {
    a: s64;
    b: s64;
}

SMALL :: Entry.[.{ 3, 1, 5 }, .{ 5, 1, 7 }];
LARGE :: s64.[10, 20, 30];
ONE :: Entry.{ 9, 2, 4 };
PAIR :: Pair.{ 1, 2 };

small_entry :: (index: s64) -> *Entry {
    return *SMALL[index];
}

large_entry :: (index: s64) -> *s64 {
    return *LARGE[index];
}

small_field :: () -> *u8 {
    return *ONE.bits;
}

pair_field :: () -> *s64 {
    return *PAIR.b;
}

small_whole :: () -> *Entry {
    return *ONE;
}

small_data :: () -> *Entry {
    return SMALL.data;
}

// Overwrites the stack the procedures above returned from.
clobber :: () -> s64 {
    bytes: [1024] u8;

    memset(bytes.data, 122, bytes.count);
    total: s64;
    for bytes total += it;

    return total;
}

main :: () {
    first := small_entry(0);
    second := small_entry(1);
    large := large_entry(2);
    bits := small_field();
    b := pair_field();
    whole := small_whole();
    data := small_data();

    assert(clobber() == 1024 * 122);
    print("% % % % % % %\n", first.*, second.*, large.*, bits.*, b.*, whole.*, data.*);
    assert(first.levels == 3 && first.group == 1 && first.bits == 5);
    assert(second.levels == 5 && second.group == 1 && second.bits == 7);
    assert(large.* == 30 && bits.* == 4 && b.* == 2 && whole.levels == 9 && data.bits == 5);
    assert(first == small_entry(0) && second == small_entry(1) && data == first);
    assert(large == large_entry(2) && bits == small_field() && b == pair_field() && whole == small_whole());
    print("ok\n");
}
