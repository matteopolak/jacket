// Opens a window and returns it, or a null window when it could not be made.
//
// - width: in window units.
// - height: in window units.
// - window_name: the title.
// - window_x: where the top left corner goes, in screen units (or inside `parent`). Leave it at -1 on
//   macOS to centre the window and on Windows for the top left of the usable screen; Linux has no such
//   default and starts at 0.
// - window_y: the same for the vertical position.
// - parent: a window to put this one in. Null makes a top-level window.
// - background_color_rgb: red, green and blue from 0 to 1, shown before the first frame is drawn.
// - wanted_msaa: samples per pixel for smoothing edges. The default is the module parameter
//   `DEFAULT_MSAA`.
//
// ```jai,no_run
// window := create_window(800, 600, "My game");
// assert(window != WT.INVALID_WINDOW);
// ```
// Sources: [@tsoding-daily-2025-02-16-making-ui-jai, 0:03:14], [@konnortimmons1297/code_searcher, code_search.jai:539], [@irvingwash/pcompa, main.jai:299]
create_window :: (width: int, height: int, window_name: string, window_x := 0, window_y := 0, parent: Window_Type = None, background_color_rgb := DEFAULT_WINDOW_CREATION_COLOR, wanted_msaa: s32 = DEFAULT_MSAA) -> Window {
    // X carries a window's size in 16 bits.
    if width <= 0 || height <= 0 || width > 0xffff || height > 0xffff return None;

    display := Connection.get_display();
    if !display return None;

    screen := XDefaultScreen(display);
    root := XRootWindow(display, screen);
    attributes := s32.[GLX_X_RENDERABLE, 1, GLX_DRAWABLE_TYPE, GLX_WINDOW_BIT, GLX_RENDER_TYPE, GLX_RGBA_BIT, GLX_X_VISUAL_TYPE, GLX_TRUE_COLOR, GLX_RED_SIZE, 8, GLX_GREEN_SIZE, 8, GLX_BLUE_SIZE, 8, GLX_ALPHA_SIZE, 8, GLX_DOUBLEBUFFER, 1, 0];
    count: s32;
    configs := glXChooseFBConfig(display, screen, attributes.data, *count);

    if !configs return None;

    defer XFree(configs);
    selected: *XVisualInfo;
    best_samples: s32 = -1;

    for index: 0..count - 1 {
        samples, buffers: s32;
        if glXGetFBConfigAttrib(display, configs[index], GLX_SAMPLE_BUFFERS, *buffers) != 0 continue;
        if buffers != 0 && glXGetFBConfigAttrib(display, configs[index], GLX_SAMPLES, *samples) != 0 continue;
        if samples > Basic.max(cast(s32) 0, wanted_msaa) || samples <= best_samples continue;

        visual := visual_for_config(display, configs[index]);
        if !visual continue;
        if selected XFree(selected);

        selected = visual;
        best_samples = samples;
    }

    if !selected return None;

    defer XFree(selected);
    colormap := XCreateColormap(display, root, selected.visual, AllocNone);
    if colormap == None return None;

    committed := false;

    defer {
        if !committed XFreeColormap(display, colormap);
    }

    color: XColor;
    color.red = cast(u16) (background_color_rgb[0] * 65535);
    color.green = cast(u16) (background_color_rgb[1] * 65535);
    color.blue = cast(u16) (background_color_rgb[2] * 65535);
    if XAllocColor(display, colormap, *color) == 0 return None;

    native: XSetWindowAttributes;
    native.colormap = colormap;
    native.background_pixel = color.pixel;
    native.event_mask = KeyPressMask | KeyReleaseMask | ButtonPressMask | ButtonReleaseMask | PointerMotionMask | StructureNotifyMask | FocusChangeMask | ExposureMask;
    actual_parent := parent;
    if actual_parent == None actual_parent = root;

    window := XCreateWindow(display, actual_parent, cast(s32) window_x, cast(s32) window_y, cast(u32) width, cast(u32) height, 0, selected.depth, InputOutput, selected.visual, CWColormap | CWBackPixel | CWEventMask, *native);
    if window == None return None;

    title := Basic.to_c_string(window_name);

    defer Basic.free(title);
    XStoreName(display, window, title);
    set_ewmh_properties(display, window, window_name);
    close_atom := XInternAtom(display, "WM_DELETE_WINDOW", 0);
    if close_atom == None || XSetWMProtocols(display, window, *close_atom, 1) == 0 {
        XDestroyWindow(display, window);
        return None;
    }

    if !Link.session.windows.allocator.proc Link.session.windows.allocator = context.default_allocator;

    Basic.array_add(*Link.session.windows, window);
    Connection.register_window(window, colormap);
    XMapWindow(display, window);
    XFlush(display);
    committed = true;

    return window;
}

#scope_module
Basic :: #import "Basic";
Posix :: #import "POSIX";
Link :: #import "internal/window/x11-link";

visual_for_config :: glXGetVisualFromFBConfig;

// The properties window managers and automation read: the title as UTF-8 (`WM_NAME` holds Latin-1
// only) and the process that owns the window.
set_ewmh_properties :: (display: *Display, window: Window, title: string) {
    XChangeProperty(display, window, XInternAtom(display, "_NET_WM_NAME", 0), XInternAtom(display, "UTF8_STRING", 0), 8, PropModeReplace, title.data, cast(s32) title.count);

    pid := cast(Atom) Posix.getpid(); // A property of 32 bits is an array of C longs, as wide as an atom.

    XChangeProperty(display, window, XInternAtom(display, "_NET_WM_PID", 0), XA_CARDINAL, 32, PropModeReplace, cast(*u8) *pid, 1);
}
