// Ours: removing the loop's entry a second time stops the program instead of miscounting the map
// test: should_fail("Extensions/Hash_Map: this entry was already removed")
#import "Basic";
H :: #import "Extensions/Hash_Map";

using,only(for_expansion) H;

main :: () {
    map: H.Map(int, int);

    H.insert(*map, 1, 1);
    H.insert(*map, 2, 2);

    for map {
        remove it;
        remove it;
        break;
    }
}

//= stdout
