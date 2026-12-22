// test: only(.WINDOWS) serial

// Closing a real window, from the program and from the system.

#load "../module.jai";
WC :: #import "Window_Creation";
Lifecycle :: #import "internal/window/lifecycle";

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

    menu := create_native_menu(window, .[.{ menu = "File", title = "Open", action = 1 }]);

    assert(menu != null);
    assert(watch_pixel_scale(window));
    destroy_native_menu(menu);
    close_window(window);
    assert(closed.count == 1 && closed[0] == window, "a closing window is announced once");
    assert(!W.IsWindow(window));
    assert(watched_scales.count == 0 && window_hooks.count == 0);

    // Another window is unaffected, and closing it twice is harmless.
    other := WC.create_window(200, 100, "survivor");

    assert(other != WT.INVALID_WINDOW);
    close_window(window);
    update_events();
    assert(W.IsWindow(other) != 0);

    // The close button only asks: the program is told and decides.
    assert(W.PostMessageW(other, W.WM_CLOSE, 0, 0) != 0);
    update_events();
    asked := false;
    for I.events_this_frame if it.type == .QUIT asked = true;

    assert(asked);
    assert(W.IsWindow(other) != 0);

    close_window(other);
    assert(!W.IsWindow(other));
    assert(closed.count == 2 && closed[1] == other);
    array_free(closed);
}

// Ours: Extensions/Desktop close_window on Win32
//= exit 0
