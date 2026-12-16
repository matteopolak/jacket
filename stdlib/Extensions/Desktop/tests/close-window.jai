// test: only(.LINUX)
#load "../module.jai";
WC :: #import "Window_Creation";
Link :: #import "internal/window/x11-link";
Lifecycle :: #import "internal/window/lifecycle";
X :: #import "X11";

closed: [..] WT.Window_Type;

on_closed :: (window: WT.Window_Type) {
    array_add(*closed, window);
}

main :: () {
    close_window(WT.INVALID_WINDOW);
    Lifecycle.listen(on_closed);

    window := WC.create_window(200, 100, "close_window");

    assert(window != WT.INVALID_WINDOW);
    update_events();
    assert(Link.window_is_ours(X.x_global_display, window));

    // Watching a window is undone by closing it.
    assert(watch_pixel_scale(window));
    close_window(window);
    assert(closed.count == 1 && closed[0] == window, "a closing window is announced once");

    // The registration ends with the close, not with the server's DestroyNotify.
    assert(!Link.window_is_ours(X.x_global_display, window));
    assert(watched_scales.count == 0);

    // Another window is unaffected, and closing it twice is harmless.
    other := WC.create_window(200, 100, "survivor");

    assert(other != WT.INVALID_WINDOW);
    close_window(window);
    update_events();
    assert(Link.window_is_ours(X.x_global_display, other));
    close_window(other);
    update_events();
    assert(!Link.window_is_ours(X.x_global_display, other));
    array_free(closed);
}

//= exit 0
