// test: only(.MACOS) serial

// A window that asks before closing stays open when its close button is pressed or the application
// is told to quit: the program hears `.QUIT` and nothing closed, and the window goes when the program
// closes it.

#load "../module.jai";
WC :: #import "Window_Creation";
Lifecycle :: #import "internal/window/lifecycle";
Close_Request :: #import "internal/window/close-request";

closed: int;

on_closed :: (window: WT.Window_Type) {
    closed += 1;
}

quits :: (window: WT.Window_Type) -> int {
    count := 0;

    for I.events_this_frame if it.type == .QUIT && it.window == window count += 1;

    return count;
}

main :: () {
    pool := Cocoa_Window.autorelease_pool();

    defer Cocoa_Window.release(pool);
    Lifecycle.listen(on_closed);

    window := WC.create_window(200, 100, "asks");

    assert(window != null);
    update_events();
    Close_Request.ask_before_close(window);

    // Twice, as a user who is refused tries again.
    for 1..2 {
        Cocoa_Window.argument_message(window, "performClose:", cast(*void) null);
        update_events();
        assert(quits(window) == 1, "the request is reported");
        assert(closed == 0, "the window is still there");
        assert(Cocoa_Window.result_message(window, "isVisible", s8) != 0);
    }

    // Quitting (the Dock, a logout, a menu item that sends `terminate:`) asks too.
    app := Cocoa_Window.result_message(Objc_Api.objc_getClass("NSApplication"), "sharedApplication", *void);

    Cocoa_Window.argument_message(app, "terminate:", cast(*void) null);
    update_events();
    assert(quits(window) == 1, "quitting is a request");
    assert(closed == 0);
    assert(Cocoa_Window.result_message(window, "isVisible", s8) != 0);

    close_window(window);
    assert(closed == 1);
}

// Ours: Extensions/UI set_close_handler on AppKit
//= exit 0
