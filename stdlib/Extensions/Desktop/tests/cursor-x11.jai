// test: only(.LINUX)
// Ours: on X11 set_mouse_cursor gives the window each standard cursor, remembers the shape, and forgets it with the window.
#load "../module.jai";
WC :: #import "Window_Creation";
X :: #import "X11";

main :: () {
    window := WC.create_window(200, 100, "cursor");

    assert(window != WT.INVALID_WINDOW);
    assert(get_mouse_cursor(window) == .ARROW);

    // Every shape reaches the server: a bad glyph or window would be an X error, which the sync reports.
    for shape: Mouse_Cursor.[.HAND, .TEXT, .RESIZE_HORIZONTAL, .RESIZE_VERTICAL, .ARROW, .HAND] {
        set_mouse_cursor(window, shape);
        X.XSync(X.x_global_display, 0);
        assert(get_mouse_cursor(window) == shape);
    }

    // The same shape again changes nothing.
    set_mouse_cursor(window, .HAND);
    assert(get_mouse_cursor(window) == .HAND);

    // A window that does not exist has no cursor to set.
    set_mouse_cursor(WT.INVALID_WINDOW, .TEXT);
    assert(get_mouse_cursor(WT.INVALID_WINDOW) == .ARROW);

    forget_cursor(window);
    assert(get_mouse_cursor(window) == .ARROW);
}

//= exit 0
