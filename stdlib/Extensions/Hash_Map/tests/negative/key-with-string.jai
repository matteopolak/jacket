// test: compile_fail("Hash_Map: a key that holds a string, a view or resizable array, a float or padding cannot be hashed as bytes")
#import "Basic";
Map :: #import "Extensions/Hash_Map";

Named :: struct {
    id: s64;
    name: string;
}

same :: (a: Named, b: Named) -> bool {
    return a.id == b.id;
}

main :: () {
    map: Map.Map(Named, int, equal = same);

    Map.insert(*map, .{ 1, "a" }, 3);
}
