// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm") serial
// `find_window_info` returns what Simp keeps for a window it has drawn into, and null for any other.
#import "Basic";
#import "Window_Creation";
#import "Input";
#import "Simp";

main :: () {
    win := create_window(200, 150, "find window info");
    other := create_window(100, 100, "unused window");

    assert(find_window_info(win) == null, "a window that was never drawn into is unknown");

    set_render_target(win);
    update_window_events();

    info := find_window_info(win);

    assert(info != null, "a window that was drawn into is known");
    assert(info.window == win, "the entry is the window's own");
    assert(find_window_info(other) == null, "another window stays unknown");
    print("ok\n");
}

// Cites: [@focus-editor/focus, modules/Simp/backend/gl.jai:162], [@jblow-stream-2022-02-11-dangerous-nights-crew-florida-edition, 1:58:45]
//= stdout
//| ok
//= exit 0
