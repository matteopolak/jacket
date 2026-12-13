// A procedure that a module declares with the same parameter types as one it re-exports replaces it for the importer,
// as `AddClipboardFormatListener` redeclared beside `using #import "Windows"` does. The re-exported procedures with other
// parameters stay in the overload set.
#import "Basic";
#import "Reexport_Shadow";

main :: () {
    assert(target(5) == "own");
    assert(target("abc") == 3);
    assert(untouched(1) == 101);

    print("ok\n");
}
