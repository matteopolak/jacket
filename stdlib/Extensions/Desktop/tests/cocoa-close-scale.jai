// test: only(.MACOS) serial

// A backing-properties notification on a watched window becomes one scale event, and a real window closes, from the
// program and from its close button. The runner's display cannot change scale, so the watch is told the window had
// another scale before and the notification is posted as AppKit posts it.

#load "../module.jai";
WC :: #import "Window_Creation";
Lifecycle :: #import "internal/window/lifecycle";

closed: [..] WT.Window_Type;

on_closed :: (window: WT.Window_Type) {
    array_add(*closed, window);
}

notify_scale :: (window: *void) {
    center := Objc_Api.NSNotificationCenter.defaultCenter();
    Post :: #type (center: *void, selector: Objc_Api.Selector, name: *void, object: *void) #c_call;
    post := cast(Post) desktop_send;
    post(cast(*void) center, Objc_Api.selector("postNotificationName:object:"), Cocoa_Window.native_string("NSWindowDidChangeBackingPropertiesNotification"), window);
}

asked_to_quit :: () -> bool {
    for I.events_this_frame if it.type == .QUIT return true;
    return false;
}

main :: () {
    pool := Cocoa_Window.autorelease_pool();

    defer Cocoa_Window.release(pool);
    Lifecycle.listen(on_closed);

    window := WC.create_window(320, 200, "scale");

    assert(window != null);
    update_events();

    scale := get_pixel_scale(window);

    assert(scale >= 1);
    assert(watch_pixel_scale(window));
    assert(!watch_pixel_scale(window), "watching twice is harmless");
    notify_scale(window);
    update_events();
    assert(scale_events.count == 0);

    untrack_scale(window);
    assert(track_scale(window, scale + 1));
    notify_scale(window);
    notify_scale(window);
    update_events();
    assert(scale_events.count == 1 && scale_events[0].window == window && scale_events[0].scale == scale);
    update_events();
    assert(scale_events.count == 0);

    close_window(window);
    assert(closed.count == 1 && closed[0] == window, "a closing window is announced once");
    assert(watched_scales.count == 0);

    // The close button, as a click on it does it. The program hears of it and then releases the window.
    other := WC.create_window(200, 100, "button");

    assert(other != null);
    update_events();
    Cocoa_Window.argument_message(other, "performClose:", cast(*void) null);
    update_events();
    assert(asked_to_quit());
    assert(closed.count == 2 && closed[1] == other);
    close_window(other);
    assert(closed.count == 2, "releasing a closed window announces nothing");
    array_free(closed);
}

// Ours: Extensions/Desktop close_window and scale events on AppKit
//= exit 0
