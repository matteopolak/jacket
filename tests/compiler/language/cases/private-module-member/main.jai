// A `#scope_module` declaration is visible inside its module only, so the importer cannot name it.
// Cites: [@reddit-2024-07-03-what-do-scope-module-scope-file-lbeg441], [@jblow-stream-2025-07-14-compiler-game-programming, 2:38:12]
#import "Visible_Module";

main :: () {
    value := module_private;
}
