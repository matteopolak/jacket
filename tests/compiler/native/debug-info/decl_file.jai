// Ours: the debug information jaic writes for a variable of another file's macro
// Native debug information fixture (crates/jaic-cli/tests/debug_info/files.rs): the local a macro
// declares is listed in `main`, and declared where the macro is written.
#import "Basic";
#load "decl_file_macro.jai";

main :: () {
    own := 2;
    add_one(own);
}
