// The editor program: opens a window, makes the UI's GPU, lets the editor's renderer borrow that
// GPU's device, fills the world with the procedural demo scene (or opens a project) and runs until
// the window closes. Build with `jaic main.jai -exe editor` from this folder; it needs a display and
// a GPU adapter. `run_editor` (app.jai) lists the arguments; `build.jai` builds the editor with a
// project's scripts.

#import,dir "../editor";

main :: () {
    run_editor();
}
