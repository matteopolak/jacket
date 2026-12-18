// The editor with a project's scripts and editor plugins compiled in. Build it through `build.jai`, which adds the
// project's `scripts/` and `editor/` files and writes `register_scripts` and `register_editor_plugins`; `main.jai`
// is the editor without them.
//
// Scripts see what this file imports without a name: Basic, Linear, Color, the Engine and Engine_Math, as
// in a game's own `main.jai`. The editor is imported by name, so its names never clash with a
// script's. Plugins reach the editor as `Ed` and the UI library as `UI`.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
// jailint: allow(unused_import) the plugins use it
UI :: #import "Extensions/UI";
Ed :: #import,dir "../editor";

main :: () {
    Ed.run_editor(register_scripts, register_editor_plugins);
}
