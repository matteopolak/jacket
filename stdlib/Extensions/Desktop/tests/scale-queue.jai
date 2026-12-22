// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs a native desktop, which Android, iOS and wasm do not have")

#load "../module.jai";

// Window handles are integers on Linux and pointers elsewhere; no native window is touched.
handle :: (number: int) -> WT.Window_Type {
    #if OS == .LINUX return cast(WT.Window_Type) number;
    else return cast(WT.Window_Type) cast(*void) number;
}

main :: () {
    window := handle(7);

    // A window the extension does not watch never produces an event.
    scale_changed(window, 2);
    assert(scale_events.count == 0 && pending_scales.count == 0);

    assert(track_scale(window, 1));
    assert(!track_scale(window, 1), "a window is tracked once");

    // The same scale is not a change.
    scale_changed(window, 1);
    assert(pending_scales.count == 0);

    // A change between pumps waits for the next pump, and the latest scale wins.
    scale_changed(window, 2);
    scale_changed(window, 1.25);
    assert(scale_events.count == 0 && pending_scales.count == 1);
    begin_desktop_events();
    assert(scale_events.count == 1 && scale_events[0].window == window && scale_events[0].scale == 1.25);
    assert(pending_scales.count == 0);

    // A change during a pump is delivered by that pump, and the next pump starts empty.
    scale_changed(window, 2);
    assert(scale_events.count == 1 && scale_events[0].scale == 2, "a window has one event, the latest");
    begin_desktop_events();
    assert(scale_events.count == 0);
    pumping_events = false;

    // Closing a window drops what was queued for it.
    scale_changed(window, 1);
    untrack_scale(window);
    assert(pending_scales.count == 0);
    scale_changed(window, 3);
    assert(pending_scales.count == 0);
    assert(track_scale(window, 3));
    untrack_scale(window);
    array_free(scale_events);
    array_free(pending_scales);
}

//= exit 0
