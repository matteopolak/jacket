// test: only(.LINUX)
#load "../module.jai";
WC :: #import "Window_Creation";
X :: #import "X11";

set_dpi :: (dpi: string) {
    display := X.x_global_display;
    atom := X.XInternAtom(display, "RESOURCE_MANAGER", 0);
    text := tprint("Xft.dpi:\t%\n", dpi);

    X.XChangeProperty(display, X.XDefaultRootWindow(display), atom, X.XA_STRING, 8, X.PropModeReplace, text.data, cast(s32) text.count);
    X.XSync(display, 0);
}

main :: () {
    window := WC.create_window(200, 100, "scale");

    assert(window != WT.INVALID_WINDOW);
    display := X.x_global_display;
    atom := X.XInternAtom(display, "RESOURCE_MANAGER", 0);

    set_dpi("96");
    update_events();
    assert(watch_pixel_scale(window));
    assert(!watch_pixel_scale(window), "watching twice is harmless");
    update_events();
    assert(scale_events.count == 0);
    assert(get_pixel_scale(window) == 1);

    // A new Xft.dpi on the root window reaches every watched window once.
    set_dpi("192");
    update_events();
    assert(scale_events.count == 1 && scale_events[0].window == window && scale_events[0].scale == 2);
    update_events();
    assert(scale_events.count == 0);

    // Writing the same value again is not a change.
    set_dpi("192");
    update_events();
    assert(scale_events.count == 0);

    set_dpi("120");
    update_events();
    assert(scale_events.count == 1 && scale_events[0].scale == 1.25);

    // An unwatched window no longer hears about it.
    close_window(window);
    set_dpi("96");
    update_events();
    assert(scale_events.count == 0);
    X.XDeleteProperty(display, X.XDefaultRootWindow(display), atom);
    X.XSync(display, 0);
}

//= exit 0
