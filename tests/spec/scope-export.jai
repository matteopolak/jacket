// Conformance for docs/spec/basics/scope-export.md.
#import "Basic";
E :: #import "Export_Pack";

#scope_file

// A loaded file starts in export scope, even from a file scope.
#load "modules/export_piece.jai";

file_private := 23;

#scope_export

main :: () {
    // Export into the parent scope: declarations are public by default.
    assert(E.public_in_root == 13 && E.public_from_loaded_file == 19, "declarations of a module and its loaded file are exported");

    // Visibility: the file scope is private; restoring the export scope exports what follows.
    assert(!#exists(E.private_in_root) && !#exists(E.private_in_loaded_file), "file scope declarations stay private");
    assert(E.restored == 6, "the export scope restored after a private part");
    assert(E.module_value == 8, "module scope names are reached through the module name");

    // An exported overload exports every declaration on its list.
    assert(E.over(1) == 1 && E.over(1.5) == 2, "an exported overload list exports all its declarations");

    // A loaded file starts in export scope, even when the caller is in file scope.
    assert(exported_from_loaded_file == 37, "loaded file starts in export scope");
    assert(file_private == 23, "a file-local declaration is visible in its file");

    print("ok\n");
}
