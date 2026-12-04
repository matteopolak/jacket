/// Desktop DPI scale from Xft.dpi, or a rounded screen-size estimate. Sizes and input remain pixels.
//
// ```jai,no_run
// window := create_window(800, 600, "scale");
// scale := get_pixel_scale(window); // metadata for UI/font sizing; dimensions are already pixels
// ```
get_pixel_scale :: (win: Window) -> float {
    if win == None return 1;

    display := Connection.get_display();
    if !display return 1;

    // Read the root property rather than XResourceManagerString's connection-time
    // snapshot so xrdb changes are visible on the next query.
    resource := XInternAtom(display, "RESOURCE_MANAGER", 1);
    actual: Atom;
    format: s32;
    count, remaining: u64;
    bytes: *u8;

    if resource && XGetWindowProperty(display, XDefaultRootWindow(display), resource, 0, 16384, 0, XA_STRING, *actual, *format, *count, *remaining, *bytes) == 0 {
        defer if bytes XFree(bytes);

        if actual == XA_STRING && format == 8 && remaining == 0 {
            dpi := xft_dpi(string.{ cast(s64) count, bytes });
            if dpi > 0 return dpi_scale(dpi);
        }
    }

    attributes: XWindowAttributes;
    if XGetWindowAttributes(display, win, *attributes) == 0 return 1;

    millimeters := XWidthMMOfScreen(attributes.screen);
    if millimeters <= 0 return 1;

    dpi := cast(float) XWidthOfScreen(attributes.screen) * 25.4 / cast(float) millimeters;

    return dpi_scale(dpi, true);
}

// Where the window's drawing area is on the screen and how big it is: `x, y, width, height, success`.
//
// - right_handed: counts `y` up from the bottom of the screen instead of down from the top.
//
// ```jai,no_run
// window := create_window(800, 600, "size");
// x, y, width, height, ok := get_dimensions(window, false);
// assert(ok && width > 0);
// ```
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:588], [@arjenwitteveen/jai-midi, examples/keys.jai:142], [@qiekn/enigmash, src/editor/editor.jai:1045]
get_dimensions :: (win: Window, right_handed: bool) -> (x: s32, y: s32, width: s32, height: s32, success := true) {
    if win == None return 0, 0, 0, 0, false;

    dpy := Connection.get_display();
    if !dpy return 0, 0, 0, 0, false;

    attributes: XWindowAttributes;
    if XGetWindowAttributes(dpy, win, *attributes) == 0 return 0, 0, 0, 0, false;

    child: Window;
    root_x, root_y: s32;

    if XTranslateCoordinates(dpy, win, attributes.root, 0, 0, *root_x, *root_y, *child) == 0 return 0, 0, 0, 0, false;
    if right_handed root_y = XHeightOfScreen(attributes.screen) - root_y - attributes.height;

    return root_x, root_y, attributes.width, attributes.height, true;
}

// Where the mouse is, in window coordinates: `x, y, success`.
//
// - right_handed: counts `y` up from the bottom of the window instead of down from the top.
// Sources: [@qiekn/enigmash, src/editor/editor.jai:840], [@mohankumargupta/shortcuts, shortcuts.jai:107], [@danieltan1517/game_of_life_hashlife, hashlife_ui.jai:329]
get_mouse_pointer_position :: (dpy: *Display, win: Window, right_handed: bool) -> x: int, y: int, success: bool {
    if !dpy || win == None return 0, 0, false;

    root, child: Window;
    root_x, root_y, window_x, window_y: s32;
    mask: u32;

    if XQueryPointer(dpy, win, *root, *child, *root_x, *root_y, *window_x, *window_y, *mask) == 0 return 0, 0, false;

    if right_handed {
        attributes: XWindowAttributes;
        if XGetWindowAttributes(dpy, win, *attributes) == 0 return 0, 0, false;
        window_y = attributes.height - 1 - window_y;
    }

    return window_x, window_y, true;
}

// Where the mouse is, in window coordinates: `x, y, success`.
//
// - right_handed: counts `y` up from the bottom of the window instead of down from the top.
//
// ```jai,no_run
// window := create_window(800, 600, "pointer");
// x, y, ok := get_mouse_pointer_position(window, false);
// ```
// Sources: [@qiekn/enigmash, src/editor/editor.jai:840], [@mohankumargupta/shortcuts, shortcuts.jai:107], [@danieltan1517/game_of_life_hashlife, hashlife_ui.jai:329]
get_mouse_pointer_position :: (win: Window, right_handed: bool) -> x: int, y: int, success: bool {
    if win == None return 0, 0, false;
    return get_mouse_pointer_position(Connection.get_display(), win, right_handed);
}

// Where the mouse is, in window coordinates: `x, y, success`.
//
// - right_handed: counts `y` up from the bottom of the window instead of down from the top.
//
// ```jai,no_run
// x, y, ok := get_mouse_pointer_position();
// ```
// Sources: [@qiekn/enigmash, src/editor/editor.jai:840], [@mohankumargupta/shortcuts, shortcuts.jai:107], [@danieltan1517/game_of_life_hashlife, hashlife_ui.jai:329]
get_mouse_pointer_position :: inline (right_handed := false) -> x: int, y: int, success: bool {
    dpy := Connection.get_display();
    if !dpy return 0, 0, false;
    return get_mouse_pointer_position(dpy, XDefaultRootWindow(dpy), right_handed);
}

// Switches the window between full screen and its normal size. Returns whether it worked and the new size.
//
// - desire_fullscreen: true to go full screen, false to go back.
// - saved: where the old position and size are kept while full screen, to restore them on the way
//   back.
//
// ```jai,no_run
// window := create_window(800, 600, "full screen");
// saved: Saved_Window_Info;
// ok, width, height := toggle_fullscreen(window, true, *saved);
// toggle_fullscreen(window, false, *saved);
// ```
// Sources: [@qiekn/enigmash, src/main.jai:83], [@thegag96/raspberry-jai, src/main.jai:28], [@jdiaz97/bombjai, src/core/main.jai:98]
toggle_fullscreen :: (win: Window, desire_fullscreen: bool, saved: *Saved_Window_Info) -> success: bool, width: s32, height: s32 {
    if win == None return false, 0, 0;

    dpy := Connection.get_display();
    if !dpy return false, 0, 0;

    fullscreen := XInternAtom(dpy, "_NET_WM_STATE_FULLSCREEN", 0);
    state := XInternAtom(dpy, "_NET_WM_STATE", 0);

    if fullscreen == None || state == None return false, 0, 0;

    root := XDefaultRootWindow(dpy);

    event: XEvent;
    event.xclient.type = ClientMessage;
    event.xclient.window = win;
    event.xclient.message_type = state;
    event.xclient.format = 32;
    event.xclient.data.l[0] = cast(s64) desire_fullscreen;
    event.xclient.data.l[1] = cast(s64) fullscreen;
    event.xclient.data.l[3] = 1;
    if XSendEvent(dpy, root, 0, SubstructureRedirectMask | SubstructureNotifyMask, *event) == 0 return false, 0, 0;

    XFlush(dpy);
    _, _, width, height, ok := get_dimensions(win, false);

    // EWMH requests are asynchronous; dimensions describe the current native window.
    return ok, width, height;
}
