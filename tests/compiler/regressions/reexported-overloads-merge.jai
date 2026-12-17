// A module's own procedures and the procedures of a module it re-exports with the same name are
// one overload set for the importer.
#import "Basic";
#import "Reexported_Overload";

main :: () {
    assert(combine(1, 2, 3) == 6);
    assert(combine(1, "ab") == 3);

    print("ok\n");
}
// Cites: [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:37:32], [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 1:48:38]
