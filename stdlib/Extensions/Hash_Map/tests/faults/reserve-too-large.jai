// Ours: reserving more entries than any map can size fails instead of looping forever
// test: should_fail("Hash_Map: that many entries cannot be sized")
Map :: #import "Extensions/Hash_Map";

main :: () {
    map: Map.Map(int, int);
    Map.reserve(*map, 0x7fff_ffff_ffff_ffff);
}

//= stdout
