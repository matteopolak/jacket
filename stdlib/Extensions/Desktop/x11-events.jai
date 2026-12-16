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
Lifecycle :: #import "internal/window/lifecycle";
Link :: #import "internal/window/x11-link";
