// Xlib requests retain the connection's existing asynchronous error handler.
// Integer return values of queued drawing requests are not server statuses.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:38:23], [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:02:39], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 4:03:14]
init_global_display :: () {
    if x_connection.display return;
    if XInitThreads() == 0 binding_abort();

    display := XOpenDisplay(null);
    if !display binding_abort();

    x_connection.display = display;
    x_connection.atoms.delete_window = XInternAtom(display, "WM_DELETE_WINDOW", 0);
    x_connection.atoms.protocols = XInternAtom(display, "WM_PROTOCOLS", 0);
    x_connection.atoms.demands_attention = XInternAtom(display, "_NET_WM_STATE_DEMANDS_ATTENTION", 0);
    x_connection.atoms.wm_state = XInternAtom(display, "_NET_WM_STATE", 0);
    x_connection.atoms.fullscreen = XInternAtom(display, "_NET_WM_STATE_FULLSCREEN", 0);
    x_connection.atoms.clipboard = XInternAtom(display, "CLIPBOARD", 0);
    x_connection.atoms.utf8 = XInternAtom(display, "UTF8_STRING", 0);
    x_connection.atoms.targets = XInternAtom(display, "TARGETS", 0);
    x_connection.atoms.multiple = XInternAtom(display, "MULTIPLE", 0);
    x_connection.atoms.atom = XInternAtom(display, "ATOM", 0);
    x_connection.atoms.unrelated = XInternAtom(display, "JXSelectionWindowProperty", 0);
    x_connection.atoms.bmp = XInternAtom(display, "image/bmp", 0);
    x_connection.dnd.aware = XInternAtom(display, "x_connection.dnd.aware", 0);
    x_connection.dnd.enter = XInternAtom(display, "x_connection.dnd.enter", 0);
    x_connection.dnd.position = XInternAtom(display, "x_connection.dnd.position", 0);
    x_connection.dnd.status = XInternAtom(display, "x_connection.dnd.status", 0);
    x_connection.dnd.type_list = XInternAtom(display, "x_connection.dnd.type_list", 0);
    x_connection.dnd.copy = XInternAtom(display, "x_connection.dnd.copy", 0);
    x_connection.dnd.drop = XInternAtom(display, "x_connection.dnd.drop", 0);
    x_connection.dnd.leave = XInternAtom(display, "x_connection.dnd.leave", 0);
    x_connection.dnd.finished = XInternAtom(display, "x_connection.dnd.finished", 0);
    x_connection.dnd.selection = XInternAtom(display, "x_connection.dnd.selection", 0);
    x_connection.dnd.proxy = XInternAtom(display, "x_connection.dnd.proxy", 0);
    XSetLocaleModifiers("");
    x_connection.input_method = XOpenIM(display, null, null, null);
    if x_connection.input_method {
        x_connection.input_context = XCreateIC(x_connection.input_method, XNInputStyle,
                                          cast(u64) (XIMPreeditNothing | XIMStatusNothing), cast(*void) null);
    }

    blank: u8;
    pixmap := XCreateBitmapFromData(display, XDefaultRootWindow(display), *blank, 1, 1);

    if pixmap == 0 binding_abort();

    color: XColor;

    x_connection.blank_cursor = XCreatePixmapCursor(display, pixmap, pixmap, *color, *color, 0, 0);
    XFreePixmap(display, pixmap);
    if x_connection.blank_cursor == 0 binding_abort();

    xdnd_context_reset(*x_connection.drag);
}

// Makes `window` and its ancestors accept drops of the data types named in `typelist`.
//
// Publishes the types as the window's `x_connection.dnd.type_list`, sets `x_connection.dnd.aware` on the window and every ancestor up
// to the root, and replaces the list kept by an earlier call. Aborts when [init_global_display] has not run
// or `window` is 0.
// Sources: [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:38:22], [@jblow-stream-2025-03-19-macrodata-refinement, 0:49:52], [@jblow-stream-2023-01-31-compilermans, 3:08:55]
enable_drag_and_drop :: (window: Window, typelist: [] string) {
    display := x_connection.display;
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
    XChangeProperty(display, window, x_connection.dnd.type_list, XA_ATOM, 32, PropModeReplace,
                    cast(*u8) atoms.data, cast(s32) atoms.count);

    if x_connection.drop.accepted_types.data {
        previous_allocator := context.allocator;
        context.allocator = binding_typelist_allocator;
        defer context.allocator = previous_allocator;
        B.array_free(x_connection.drop.accepted_types);
    }

    binding_typelist_allocator = context.allocator;
    x_connection.drop.accepted_types = atoms;
    version: u64 = XDND_PROTOCOL_VERSION;
    current := window;

    while current != 0 {
        XChangeProperty(display, current, x_connection.dnd.aware, XA_ATOM, 32, PropModeReplace, cast(*u8) *version, 1);
        root, parent: Window;
        children: *Window;
        count: u32;

        if XQueryTree(display, current, *root, *parent, *children, *count) == 0 binding_abort();
        if children XFree(children);
        if current == root break;

        current = parent;
    }
}

// An `XIfEvent` predicate that matches a `SelectionNotify` event whose requestor is the `Window` that `arg`
// points to.
x_selection_notify_predicate :: (#discard display: *Display, event: *XEvent, arg: XPointer) -> Bool #c_call {
    return cast(s32) ifx event.type == SelectionNotify && event.xselection.requestor == <<cast(*Window) arg then 1 else 0;
}

// Frees the clipboard contents this process owns. Aborts when [init_global_display] has not run.
// Sources: [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:45:37]
x_release_clipboard_data :: () {
    display := x_connection.display;
    if !display binding_abort();

    XLockDisplay(display);
    defer XUnlockDisplay(display);
    ClipboardOwned.release(*x_connection.clipboard);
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
    event.xclient.data.l[0] = NET_WM_STATE_ADD;
    event.xclient.data.l[1] = cast(s64) attention;
    event.xclient.data.l[3] = 1; // EWMH: source is an ordinary application.
    if XSendEvent(display, attributes.root, 0,
                  SubstructureNotifyMask | SubstructureRedirectMask, *event) == 0 binding_abort();
}

// Shows a window with `msg` and the buttons of `style`, waits for the user's answer, and returns it.
//
// Opens its own connection when [init_global_display] has not run. A nonzero `parent` makes the box
// transient for that window. Enter or space picks the focused button; Tab and the arrow keys move the
// focus. Closing the box or pressing Escape answers with the style's cancel choice: Abort, OK, No or
// Cancel, whichever the style offers. Aborts on an unknown `style`.
x_message_box :: (parent: Window, msg: string, caption: string, style: X_Dialog_Buttons) -> X_Dialog_Answer {
    display := x_connection.display;
    owns_display := !display;

    if owns_display display = XOpenDisplay(null);
    if !display binding_abort();

    defer if owns_display XCloseDisplay(display);

    choices: Binding_Message_Choices;

    if style == .ABORT_RETRY_IGNORE {
        choices.labels = .["Abort", "Retry", "Ignore"];
        choices.responses = .[.ABORT, .RETRY, .IGNORE];
        choices.count = 3;
        choices.dismiss = .ABORT;
    } else if style == .CANCEL_TRY_CONTINUE {
        choices.labels = .["Cancel", "Try again", "Continue"];
        choices.responses = .[.CANCEL, .TRY_AGAIN, .CONTINUE];
        choices.count = 3;
    } else if style == .OK {
        choices.labels[0] = "OK";
        choices.responses[0] = .OK;
        choices.count = 1;
        choices.dismiss = .OK;
    } else if style == .OK_CANCEL {
        choices.labels = .["OK", "Cancel", ""];
        choices.responses = .[.OK, .CANCEL, .CANCEL];
        choices.count = 2;
    } else if style == .RETRY_CANCEL {
        choices.labels = .["Retry", "Cancel", ""];
        choices.responses = .[.RETRY, .CANCEL, .CANCEL];
        choices.count = 2;
    } else if style == .YES_NO || style == .YES_NO_CANCEL {
        choices.labels = .["Yes", "No", "Cancel"];
        choices.responses = .[.YES, .NO, .CANCEL];
        choices.count = cast(s32) ifx style == .YES_NO then 2 else 3;
        choices.dismiss = ifx style == .YES_NO then .NO else .CANCEL;
    } else {
        binding_abort();
    }

    window := x_toolkit_create_simple_window(display, 0, 480, 240, caption);
    if window == 0 binding_abort();

    window_live := true;

    defer if window_live XDestroyWindow(display, window);
    if parent != 0 XSetTransientForHint(display, window, parent);

    x_lock_window_size(display, window, 480, 240);
    closing := XInternAtom(display, "WM_DELETE_WINDOW", 0);
    protocols := XInternAtom(display, "WM_PROTOCOLS", 0);

    if closing == 0 || protocols == 0 binding_abort();
    if XSetWMProtocols(display, window, *closing, 1) == 0 binding_abort();

    XSelectInput(display, window, ExposureMask | KeyPressMask | ButtonPressMask | ButtonReleaseMask | StructureNotifyMask);
    XMapRaised(display, window);
    XFlush(display);
    focused: s32;
    pressed: s32 = -1;

    while window_live {
        event: XEvent;

        // Leave other windows' queued events for their owners. The predicate
        // is a C callback carrying only the address of this native window ID.
        XIfEvent(display, *event, binding_message_event, cast(XPointer) *window);

        if event.type == DestroyNotify {
            window_live = false;
            break;
        }

        if event.type == ClientMessage && event.xclient.message_type == protocols &&
           event.xclient.format == 32 && event.xclient.data.l[0] == cast(s64) closing {
            return choices.dismiss;
        }

        if event.type == KeyPress {
            key := XLookupKeysym(*event.xkey, 0);
            if key == XK_Escape return choices.dismiss;
            if key == XK_Return || key == XK_space return choices.responses[focused];
            if key == XK_Tab || key == XK_Right focused = (focused + 1) % choices.count;
            else if key == XK_Left focused = (focused + choices.count - 1) % choices.count;
        } else if event.type == ButtonPress && event.xbutton.button == 1 {
            pressed = binding_message_button(event.xbutton.x, event.xbutton.y, choices.count);
            if pressed >= 0 focused = pressed;
        } else if event.type == ButtonRelease && event.xbutton.button == 1 {
            selected := binding_message_button(event.xbutton.x, event.xbutton.y, choices.count);
            if pressed >= 0 && selected == pressed return choices.responses[selected];
            pressed = -1;
        }

        x_draw_textpanel(display, window, 16, 16, 448, 160, msg);

        for i: 0..choices.count - 1 {
            x_draw_button(display, window, 16 + 152 * i, 192, 136, 32,
                          i == pressed || i == focused, choices.labels[i]);
        }

        XFlush(display);
    }

    return choices.dismiss;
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

// Draws `msg` on `d` with the default graphics context; `x` and `y` give the left end of the text's baseline.
//
// Aborts when `msg` is longer than 2^31 - 1 bytes.
x_draw_string :: (dpy: *Display, d: Drawable, x: s32, y: s32, msg: string) {
    if msg.count > 0x7fff_ffff binding_abort();
    gc := XDefaultGC(dpy, XDefaultScreen(dpy));
    XDrawString(dpy, d, gc, x, y, msg.data, cast(s32) msg.count);
}

// Returns the pixel value for `col` in `cmap`. Aborts when the colour cannot be allocated.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:02:39]
x_color_to_pixel :: (dpy: *Display, cmap: Colormap, col: XColor) -> u64 {
    if XAllocColor(dpy, cmap, *col) == 0 binding_abort();
    return col.pixel;
}

// Fixes the size of `w` at `width` by `height` pixels by giving it equal minimum and maximum size hints.
x_lock_window_size :: (dpy: *Display, w: Window, width: s32, height: s32) {
    hints: XSizeHints;
    hints.flags = PMinSize | PMaxSize;
    hints.min_width = width;
    hints.max_width = width;
    hints.min_height = height;
    hints.max_height = height;
    XSetWMNormalHints(dpy, w, *hints);
}

// Returns whether `win` is one of the windows this process created on the global display.
//
// Returns false for any `display` other than the global one.
x_window_is_ours :: (display: *Display, win: Window) -> bool {
    if display != x_connection.display return false;
    for window: x_connection.windows if window == win return true;
    return false;
}

// Resets `dnd` to the state of no drag in progress.
//
// Keeps the allocation of `offered_types` and sets its count to 0.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:30:47], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:45:37], [@jblow-stream-2025-03-19-macrodata-refinement, 0:40:17]
xdnd_context_reset :: (dnd: *X_Drag_Session) {
    // Reset the logical operation while retaining the context-owned array's
    // allocation. Its owner remains responsible for final destruction.
    types := dnd.offered_types;
    initial: X_Drag_Session;
    initial.offered_types = types;
    initial.offered_types.count = 0;
    <<dnd = initial;
}

#scope_file
B :: #import "Basic";

binding_typelist_allocator: Allocator;

ClipboardOwned :: #import "internal/bindings/clipboard-owned-data";
Native_Memory :: #import "internal/bindings/native";

libc :: #library,system "c"; @native(external)

#import "internal/libc";

binding_abort :: c_abort;

Binding_Message_Choices :: struct {
    labels: [3] string;
    responses: [3] X_Dialog_Answer;
    count: s32;
    dismiss: X_Dialog_Answer = .CANCEL;
}

binding_message_event :: (#discard display: *Display, event: *XEvent, arg: XPointer) -> Bool #c_call {
    return cast(s32) ifx event.xany.window == <<cast(*Window) arg then 1 else 0;
}

binding_message_button :: (x: s32, y: s32, count: s32) -> s32 {
    if y < 192 || y >= 224 || x < 16 return -1;
    slot := (x - 16) / 152;
    if slot >= count || (x - 16) % 152 >= 136 return -1;
    return slot;
}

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

binding_panel_gc :: (dpy: *Display, window: Window) -> GC, *XFontStruct, u64, u64 {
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
