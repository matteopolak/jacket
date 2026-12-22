#scope_module
// Linux has no native hooks of its own to install on a window. This extension reads the events `Input` reads, through a
// filter that only exists while `update_events` pumps.
X11 :: #import "X11";
Hooks :: #import "internal/input/x11-hooks";
Connection :: #import "internal/window/connection";

pump_x11 :: () {
    Hooks.filter = x11_filter;
    defer Hooks.filter = null;
    I.update_window_events();
}

// The desktop publishes its text DPI as the root window's RESOURCE_MANAGER property, so a change shows as a property
// event on the root. Selecting it adds to the events the process already asked the root for.
watch_root_properties :: () {
    display := Connection.get_display();
    if !display return;

    root := X11.XDefaultRootWindow(display);
    attributes: X11.XWindowAttributes;

    if X11.XGetWindowAttributes(display, root, *attributes) == 0 return;

    X11.XSelectInput(display, root, attributes.your_event_mask | X11.PropertyChangeMask);
}

x11_filter :: (display: *X11.Display, event: *X11.XEvent) -> bool {
    if event.type == X11.PropertyNotify && event.xproperty.window == X11.XDefaultRootWindow(display) {
        if event.xproperty.atom == X11.XInternAtom(display, "RESOURCE_MANAGER", 0) {
            for watched_scales scale_changed(it.window, get_pixel_scale(it.window));
        }

        return true;
    }

    // Every event goes to the input method first. One it takes is part of a composition in progress.
    if X11.XFilterEvent(event, X11.None) != 0 return true;

    if event.type == X11.KeyPress return filter_text_key(*event.xkey);
    if event.type == X11.FocusIn || event.type == X11.FocusOut focus_text_contexts(event.xfocus.window, event.type == X11.FocusIn);

    return false;
}

// Blocks until the display connection has something to read or `seconds` have passed. Returns whether it has.
wait_x11 :: (seconds: float64) -> bool {
    display := Connection.get_display();

    if !display {
        sleep_milliseconds(cast(s32) clamp(seconds * 1000, 1, 4));
        return false;
    }

    // Events already read into the connection's queue would not make the descriptor readable.
    if X11.XPending(display) > 0 return true;

    X11.XFlush(display);

    ready: Poll.pollfd;
    ready.fd = X11.XConnectionNumber(display);
    ready.events = cast(s16) Poll.POLLIN;

    return Poll.poll(*ready, 1, cast(s32) clamp(seconds * 1000 + 0.999, 1, 1000)) > 0;
}

// Ask the server for EnterNotify and LeaveNotify on `window`, next to the motion it already sends.
watch_pointer_x11 :: (window: WT.Window_Type) -> bool {
    display := Connection.get_display();
    if !display || !Link.window_is_ours(display, window) return false;

    attributes: X11.XWindowAttributes;

    if X11.XGetWindowAttributes(display, window, *attributes) == 0 return false;

    X11.XSelectInput(display, window, attributes.your_event_mask | X11.EnterWindowMask | X11.LeaveWindowMask);
    X11.XFlush(display);

    return true;
}

close_native_window :: (window: WT.Window_Type) {
    display := Connection.get_display();
    if !display || !Link.window_is_ours(display, window) return;

    Lifecycle.notify_closed(window);
    X11.XDestroyWindow(display, window);
    // The registration ends now, so closing again is harmless and the server's DestroyNotify is not needed to find out.
    Connection.release_window(window);
    X11.XFlush(display);
}

#scope_file
Poll :: #import "internal/bindings/posix/poll";
Lifecycle :: #import "internal/window/lifecycle";
Link :: #import "internal/window/x11-link";
