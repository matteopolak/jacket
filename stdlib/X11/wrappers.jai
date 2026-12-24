// The connection to the X server that [init_global_display] opens and that windows, the clipboard and the GL
// and WebGPU back ends share.
//
// Null until the first window is created or [init_global_display] runs.
// Sources: [@jai-toolbox/engine, windowed_program.jai:173], [@davidcolson/photon, modules/Input/x11.jai:435], [@pixelrifts/jai-shader-transpiler, src/backend.jai:68]
x_global_display: *Display;

// Xlib requests retain the connection's existing asynchronous error handler.
// Integer return values of queued drawing requests are not server statuses.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:38:23], [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:02:39], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 4:03:14]
init_global_display :: () {
    if x_global_display return;
    if XInitThreads() == 0 binding_abort();

    display := XOpenDisplay(null);
    if !display binding_abort();

    x_global_display = display;
    Link.session.atoms.delete_window = XInternAtom(display, "WM_DELETE_WINDOW", 0);
    Link.session.atoms.protocols = XInternAtom(display, "WM_PROTOCOLS", 0);
    Link.session.atoms.demands_attention = XInternAtom(display, "_NET_WM_STATE_DEMANDS_ATTENTION", 0);
    Link.session.atoms.wm_state = XInternAtom(display, "_NET_WM_STATE", 0);
    Link.session.atoms.fullscreen = XInternAtom(display, "_NET_WM_STATE_FULLSCREEN", 0);
    Link.session.atoms.clipboard = XInternAtom(display, "CLIPBOARD", 0);
    Link.session.atoms.utf8 = XInternAtom(display, "UTF8_STRING", 0);
    Link.session.atoms.targets = XInternAtom(display, "TARGETS", 0);
    Link.session.atoms.multiple = XInternAtom(display, "MULTIPLE", 0);
    Link.session.atoms.atom = XInternAtom(display, "ATOM", 0);
    Link.session.atoms.unrelated = XInternAtom(display, "JXSelectionWindowProperty", 0);
    Link.session.atoms.bmp = XInternAtom(display, "image/bmp", 0);
    Link.session.dnd.aware = XInternAtom(display, "XdndAware", 0);
    Link.session.dnd.enter = XInternAtom(display, "XdndEnter", 0);
    Link.session.dnd.position = XInternAtom(display, "XdndPosition", 0);
    Link.session.dnd.status = XInternAtom(display, "XdndStatus", 0);
    Link.session.dnd.type_list = XInternAtom(display, "XdndTypeList", 0);
    Link.session.dnd.copy = XInternAtom(display, "XdndActionCopy", 0);
    Link.session.dnd.drop = XInternAtom(display, "XdndDrop", 0);
    Link.session.dnd.leave = XInternAtom(display, "XdndLeave", 0);
    Link.session.dnd.finished = XInternAtom(display, "XdndFinished", 0);
    Link.session.dnd.selection = XInternAtom(display, "XdndSelection", 0);
    Link.session.dnd.proxy = XInternAtom(display, "XdndProxy", 0);
    XSetLocaleModifiers("");
    Link.session.input_method = XOpenIM(display, null, null, null);
    if Link.session.input_method {
        Link.session.input_context = XCreateIC(Link.session.input_method, XNInputStyle.data,
                                          cast(XIMStyle) (XIMPreeditNothing | XIMStatusNothing), cast(*void) null);
    }

    blank: u8;
    pixmap := XCreateBitmapFromData(display, XDefaultRootWindow(display), *blank, 1, 1);

    if pixmap == 0 binding_abort();

    color: XColor;

    Link.session.blank_cursor = XCreatePixmapCursor(display, pixmap, pixmap, *color, *color, 0, 0);
    XFreePixmap(display, pixmap);
    if Link.session.blank_cursor == 0 binding_abort();

    xdnd_context_reset(*Link.session.drag);
}

// Makes `window` and its ancestors accept drops of the data types named in `typelist`.
//
// Publishes the types as the window's `XdndTypeList` property, sets `XdndAware` on the window and every ancestor up
// to the root, and replaces the list kept by an earlier call. Aborts when [init_global_display] has not run
// or `window` is 0.
// Sources: [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:38:22], [@jblow-stream-2025-03-19-macrodata-refinement, 0:49:52], [@jblow-stream-2023-01-31-compilermans, 3:08:55]
enable_drag_and_drop :: (window: Window, typelist: [] string) {
    display := x_global_display;
    if !display || window == 0 || typelist.count > 0x7fff_ffff binding_abort();

    atoms: [..] Atom;

    for name: typelist {
        text := Native_Memory.terminated_copy(name);
        atom := XInternAtom(display, text, 0);

        Native_Memory.release(text);
        if atom == 0 binding_abort();

        B.array_add(*atoms, atom);
    }

    XLockDisplay(display);
    defer XUnlockDisplay(display);
    XChangeProperty(display, window, Link.session.dnd.type_list, XA_ATOM, 32, PropModeReplace,
                    cast(*u8) atoms.data, cast(s32) atoms.count);

    if Link.session.drop.accepted_types.data {
        previous_allocator := context.allocator;
        context.allocator = binding_typelist_allocator;
        defer context.allocator = previous_allocator;
        B.array_free(Link.session.drop.accepted_types);
    }

    binding_typelist_allocator = context.allocator;
    Link.session.drop.accepted_types = atoms;
    version: Atom = DRAG_PROTOCOL_VERSION; // A property of 32 bits is an array of C longs, as wide as an atom.
    current := window;

    while current != 0 {
        XChangeProperty(display, current, Link.session.dnd.aware, XA_ATOM, 32, PropModeReplace, cast(*u8) *version, 1);
        root, parent: Window;
        children: *Window;
        count: u32;

        if XQueryTree(display, current, *root, *parent, *children, *count) == 0 binding_abort();
        if children XFree(children);
        if current == root break;

        current = parent;
    }
}

// Frees the clipboard contents this process owns. Aborts when [init_global_display] has not run.
// Sources: [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:45:37]
x_release_clipboard_data :: () {
    display := x_global_display;
    if !display binding_abort();

    XLockDisplay(display);
    defer XUnlockDisplay(display);
    ClipboardOwned.release(*Link.session.clipboard);
}

// Creates an unmapped window of `width` by `height` pixels under `parent` and returns it.
//
// A `parent` of 0 means the root window. Sets `title` as the window name and as its UTF-8 `_NET_WM_NAME`.
// Returns 0 when a size is not positive or X cannot create the window.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:02:39], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:37:39]
x_toolkit_create_simple_window :: (dpy: *Display, parent: Window, width: s32, height: s32, title: string) -> Window {
    if !dpy || width <= 0 || height <= 0 return 0;
    if title.count > 0x7fff_ffff binding_abort();

    actual_parent := parent;
    if actual_parent == 0 actual_parent = XDefaultRootWindow(dpy);

    parent_attributes: XWindowAttributes;
    if XGetWindowAttributes(dpy, actual_parent, *parent_attributes) == 0 return 0;

    screen := XScreenNumberOfScreen(parent_attributes.screen);
    window := XCreateSimpleWindow(dpy, actual_parent, 0, 0, cast(u32) width, cast(u32) height,
                                  0, XBlackPixel(dpy, screen), XWhitePixel(dpy, screen));

    if window == 0 return 0;

    terminated := Native_Memory.terminated_copy(title);

    defer Native_Memory.release(terminated);
    XStoreName(dpy, window, terminated);

    // Modern window managers consume the explicit-length UTF-8 title property.
    name := XInternAtom(dpy, "_NET_WM_NAME", 0);
    utf8 := XInternAtom(dpy, "UTF8_STRING", 0);

    if name == 0 || utf8 == 0 binding_abort();

    XChangeProperty(dpy, window, name, utf8, 8, PropModeReplace, title.data, cast(s32) title.count);

    return window;
}

// Asks the window manager to mark `win` as needing the user's attention.
//
// Aborts when `display` or `win` is null, or the request fails.
// Sources: [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:45:37]
x_demand_attention :: (display: *Display, win: Window) {
    if !display || win == 0 binding_abort();

    attributes: XWindowAttributes;
    if XGetWindowAttributes(display, win, *attributes) == 0 binding_abort();

    state := XInternAtom(display, "_NET_WM_STATE", 0);
    attention := XInternAtom(display, "_NET_WM_STATE_DEMANDS_ATTENTION", 0);

    if state == 0 || attention == 0 binding_abort();

    event: XEvent;
    event.xclient.type = ClientMessage;
    event.xclient.display = display;
    event.xclient.window = win;
    event.xclient.message_type = state;
    event.xclient.format = 32;
    event.xclient.data.l[0] = STATE_ACTION_ADD;
    event.xclient.data.l[1] = cast(type_of(event.xclient.data.l[1])) attention;
    event.xclient.data.l[3] = 1; // EWMH: source is an ordinary application.
    if XSendEvent(display, attributes.root, 0,
                  SubstructureNotifyMask | SubstructureRedirectMask, *event) == 0 binding_abort();
}

// Fills the rectangle at `x`, `y` of `width` by `height` pixels in `w` with white and draws `msg` in black.
//
// Lines break at newlines and where the text reaches the panel's width; text below the panel is not drawn.
// Does nothing when `width` or `height` is not positive. Aborts when the rectangle does not fit 16-bit clip
// coordinates.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:02:43], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:38:22]
x_draw_textpanel :: (dpy: *Display, w: Window, x: s32, y: s32, width: s32, height: s32, msg: string) {
    if width <= 0 || height <= 0 return;

    binding_check_panel(x, y, cast(u32) width, cast(u32) height, msg);
    gc, font, black, white := binding_panel_gc(dpy, w);

    defer XFreeGC(dpy, gc);
    defer XFreeFontInfo(null, font, 1);
    binding_clip_panel(dpy, gc, x, y, cast(u32) width, cast(u32) height);
    XSetForeground(dpy, gc, white);
    XFillRectangle(dpy, w, gc, x, y, cast(u32) width, cast(u32) height);
    XSetForeground(dpy, gc, black);

    line_height := font.ascent + font.descent;
    if line_height <= 0 binding_abort();

    baseline := y + font.ascent + 2;
    begin: s64;

    while begin < msg.count && baseline + font.descent <= y + height {
        end := begin;
        line_width: s64;

        while end < msg.count && msg[end] != #char "\n" {
            measured := line_width + XTextWidth(font, msg.data + end, 1);
            if measured > width - 4 && end > begin break;

            end += 1;
            line_width = measured;
            if measured > width - 4 break;
        }

        if end > begin XDrawString(dpy, w, gc, x + 2, baseline, msg.data + begin, cast(s32) (end - begin));
        if end < msg.count && msg[end] == #char "\n" end += 1;

        begin = end;
        baseline += line_height;
    }
}

// Draws a button in `w`: a rectangle at `x`, `y` of `width` by `height` pixels with `msg` centred in it.
//
// A `pressed` button uses inverted colours. Does nothing when `width` or `height` is 0. Aborts when the
// rectangle does not fit 16-bit clip coordinates.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:02:43]
x_draw_button :: (dpy: *Display, w: Window, x: s32, y: s32, width: u32, height: u32, pressed: bool, msg: string) {
    if width == 0 || height == 0 return;

    binding_check_panel(x, y, width, height, msg);
    gc, font, black, white := binding_panel_gc(dpy, w);

    defer XFreeGC(dpy, gc);
    defer XFreeFontInfo(null, font, 1);
    binding_clip_panel(dpy, gc, x, y, width, height);
    background := ifx pressed then black else white;
    foreground := ifx pressed then white else black;

    XSetForeground(dpy, gc, background);
    XFillRectangle(dpy, w, gc, x, y, width, height);
    XSetForeground(dpy, gc, foreground);
    XDrawRectangle(dpy, w, gc, x, y, width - 1, height - 1);
    text_width := XTextWidth(font, msg.data, cast(s32) msg.count);
    line_height := font.ascent + font.descent;
    left := cast(s32) (cast(s64) x + (cast(s64) width - cast(s64) text_width) / 2);
    baseline := y + (cast(s32) height - line_height) / 2 + font.ascent;

    XDrawString(dpy, w, gc, left, baseline, msg.data, cast(s32) msg.count);
}

// Returns the pixel value for `col` in `cmap`. Aborts when the colour cannot be allocated.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:02:39]
x_color_to_pixel :: (dpy: *Display, cmap: Colormap, col: XColor) -> type_of(XColor.pixel) {
    if XAllocColor(dpy, cmap, *col) == 0 binding_abort();
    return col.pixel;
}

// Resets `dnd` to the state of no drag in progress.
//
// Keeps the allocation of `offered_types` and sets its count to 0.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:30:47], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:45:37], [@jblow-stream-2025-03-19-macrodata-refinement, 0:40:17]
xdnd_context_reset :: (dnd: *Link.Drag_State) {
    // Reset the logical operation while retaining the context-owned array's
    // allocation. Its owner remains responsible for final destruction.
    types := dnd.offered_types;
    initial: Link.Drag_State;
    initial.offered_types = types;
    initial.offered_types.count = 0;
    dnd.* = initial;
}

#scope_file
B :: #import "Basic";

// The version of the drag and drop protocol this implementation speaks.
DRAG_PROTOCOL_VERSION :: 5;

// The client message action that adds a window state.
STATE_ACTION_ADD :: 1;

binding_typelist_allocator: Allocator;

ClipboardOwned :: #import "internal/bindings/clipboard-owned-data";
Native_Memory :: #import "internal/bindings/native";

libc :: #library,system "c"; @native(external)

#import "internal/libc";

binding_abort :: c_abort;

binding_check_panel :: (x: s32, y: s32, width: u32, height: u32, msg: string) {
    // X11's clip rectangle wire coordinates are signed/unsigned 16-bit.
    if x < -32768 || x > 32767 || y < -32768 || y > 32767 || width > 65535 || height > 65535 || msg.count > 0x7fff_ffff {
        binding_abort();
    }
}

binding_clip_panel :: (dpy: *Display, gc: GC, x: s32, y: s32, width: u32, height: u32) {
    rectangle: XRectangle;
    rectangle.x = cast(s16) x;
    rectangle.y = cast(s16) y;
    rectangle.width = cast(u16) width;
    rectangle.height = cast(u16) height;
    XSetClipRectangles(dpy, gc, 0, 0, *rectangle, 1, 0);
}

binding_panel_gc :: (dpy: *Display, window: Window) -> GC, *XFontStruct, type_of(XColor.pixel), type_of(XColor.pixel) {
    if !dpy || window == 0 binding_abort();

    attributes: XWindowAttributes;
    if XGetWindowAttributes(dpy, window, *attributes) == 0 binding_abort();

    gc := XCreateGC(dpy, window, 0, null);
    if !gc binding_abort();

    font := XQueryFont(dpy, XGContextFromGC(gc));
    if !font binding_abort();

    screen := XScreenNumberOfScreen(attributes.screen);

    return gc, font, XBlackPixel(dpy, screen), XWhitePixel(dpy, screen);
}
