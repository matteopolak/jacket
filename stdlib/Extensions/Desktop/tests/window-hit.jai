// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs a native desktop, which Android, iOS and wasm do not have")
// Ours: the resize edges of a window that draws its own title bar win over what the program says is there.
#load "../module.jai";

main :: () {
    inner := Window_Hit.CAPTION;

    assert(resolve_window_hit(800, 600, 8, 400, 20, inner) == .CAPTION);
    assert(resolve_window_hit(800, 600, 8, 400, 3, inner) == .TOP);
    assert(resolve_window_hit(800, 600, 8, 3, 300, inner) == .LEFT);
    assert(resolve_window_hit(800, 600, 8, 796, 300, inner) == .RIGHT);
    assert(resolve_window_hit(800, 600, 8, 400, 597, inner) == .BOTTOM);
    assert(resolve_window_hit(800, 600, 8, 2, 2, inner) == .TOP_LEFT);
    assert(resolve_window_hit(800, 600, 8, 799, 1, inner) == .TOP_RIGHT);
    assert(resolve_window_hit(800, 600, 8, 1, 599, inner) == .BOTTOM_LEFT);
    assert(resolve_window_hit(800, 600, 8, 799, 599, inner) == .BOTTOM_RIGHT);

    // A maximized window has no edges, and a point outside the window is left to the program.
    assert(resolve_window_hit(800, 600, 0, 2, 2, inner) == .CAPTION);
    assert(resolve_window_hit(800, 600, 8, -1, 300, .CLIENT) == .CLIENT);
    assert(resolve_window_hit(800, 600, 8, 400, 300, .MAXIMIZE) == .MAXIMIZE);
}

//= exit 0
