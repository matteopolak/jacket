// test: compile_fail("Hash_Map: a key that holds a string, a view or resizable array, a float or padding cannot be hashed as bytes")
#import "Basic";
Map :: #import "Extensions/Hash_Map";

Padded :: struct {
    small: u8;
    large: s64;
}

same :: (a: Padded, b: Padded) -> bool {
    return a.large == b.large;
}

main :: () {
    map: Map.Map(Padded, int, equal = same);

    Map.insert(*map, .{ 1, 2 }, 3);
}
