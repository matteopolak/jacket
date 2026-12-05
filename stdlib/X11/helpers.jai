// What the X11 wrappers share, and the Xlib macros that the headers define in terms of the display's own fields.
//
// The macros follow Xlib.h: `DefaultScreen` reads the display record, `ScreenOfDisplay` indexes its screens, and the
// rest read the screen. The drag and drop atoms and the protocol version come from the XDND specification
// (freedesktop.org), the window state values from the EWMH specification.

#scope_file
libX11 :: #library,system "X11"; @native(external)
#scope_export

Bool :: s32;

Status :: s32;

// `_NET_WM_STATE` client message actions, as the EWMH specification numbers them.
NET_WM_STATE_REMOVE :: 0;

NET_WM_STATE_ADD :: 1;

NET_WM_STATE_TOGGLE :: 2;

// The version of XDND this implementation speaks.
XDND_PROTOCOL_VERSION :: 5;

// The text and pixels that the program offers on the clipboard.
X_Clipboard :: struct {
    text: string;

    pixels: *u8;
    width: s32;
    height: s32;
    pitch: s32;
}

// The atoms looked up once per connection.
X_Atoms :: struct {
    protocols: Atom;
    delete_window: Atom;
    demands_attention: Atom;
    wm_state: Atom;
    fullscreen: Atom;

    clipboard: Atom;
    utf8: Atom;
    targets: Atom;
    multiple: Atom;
    atom: Atom;
    png: Atom;
    bmp: Atom;
    jpeg: Atom;

    // An atom no message uses, for requests that need a property name to write to.
    unrelated: Atom;
}

// The XDND atoms: the property and message names of the specification, and the three actions.
X_Dnd_Atoms :: struct {
    aware: Atom;
    enter: Atom;
    position: Atom;
    status: Atom;
    type_list: Atom;
    drop: Atom;
    leave: Atom;
    finished: Atom;
    selection: Atom;
    proxy: Atom;

    copy: Atom;
    move: Atom;
    link: Atom;
}

X_Drag_Stage :: enum {
    DROP_IDLE :: 0;
    DROP_CONVERTING :: 1;
    DROP_ENTERED :: 2;
}

// One drag that is over a window of the program.
X_Drag_Session :: struct {
    stage := X_Drag_Stage.DROP_IDLE;

    protocol_version := 0;
    offered_types: [..] Atom;
    source_window: Window;

    wants_position := false;
    accepts := false;

    rectangle: XRectangle;
    target_window: Window;
    target_toplevel: Window;
    root_window: Window;
    agreed_action: Atom;
    wanted_type: Atom;
    x: s32;
    y: s32;
    time: Time;
}

// The data of the latest drop, and what the program accepts.
X_Drop_Data :: struct {
    data: [..] u8;
    x: int;
    y: int;

    reply_type: Atom;
    reply_action: Atom;

    accepted_types: [..] Atom;
    accepted_actions: [..] Atom;
}

X_Dialog_Answer :: enum {
    ABORT;
    CANCEL;
    CONTINUE;
    IGNORE;
    NO;
    OK;
    RETRY;
    TRY_AGAIN;
    YES;
}

X_Dialog_Buttons :: enum {
    ABORT_RETRY_IGNORE;
    CANCEL_TRY_CONTINUE;
    OK;
    OK_CANCEL;
    RETRY_CANCEL;
    YES_NO;
    YES_NO_CANCEL;
}

// The state of the program's connection to the X server.
X_Connection :: struct {
    display: *Display;

    input_method: XIM;
    input_context: XIC;
    blank_cursor: Cursor;

    atoms: X_Atoms;
    dnd: X_Dnd_Atoms;

    clipboard: X_Clipboard;
    windows: [..] Window;
    drag: X_Drag_Session;
    drop: X_Drop_Data;
}

x_connection: X_Connection;

// The screen of `display` that it opens by default, as the macro of Xlib.h reads it from the display record.
DefaultScreen :: inline (display: *Display) -> s32 {
    return (cast(_XPrivDisplay) display).default_screen;
}

ScreenOfDisplay :: inline (display: *Display, screen: s32) -> *Screen {
    return *(cast(_XPrivDisplay) display).screens[screen];
}

DefaultScreenOfDisplay :: inline (display: *Display) -> *Screen {
    return ScreenOfDisplay(display, DefaultScreen(display));
}

DefaultRootWindow :: inline (display: *Display) -> Window {
    return DefaultScreenOfDisplay(display).root;
}

DefaultGC :: inline (display: *Display, screen: s32) -> GC {
    return ScreenOfDisplay(display, screen).default_gc;
}

DefaultVisual :: inline (display: *Display, screen: s32) -> *Visual {
    return ScreenOfDisplay(display, screen).root_visual;
}

BlackPixel :: inline (display: *Display, screen: s32) -> u64 {
    return ScreenOfDisplay(display, screen).black_pixel;
}

WhitePixel :: inline (display: *Display, screen: s32) -> u64 {
    return ScreenOfDisplay(display, screen).white_pixel;
}

// Frees `image` through the function its record holds, as the `XDestroyImage` macro of Xutil.h does.
XDestroyImage :: inline (image: *XImage) -> s32 {
    return image.f.destroy_image(image);
}

// An `XColor` for an 8-bit-per-channel color, with all three channels marked as set.
x_color_from_rgb :: (r: u8, g: u8, b: u8) -> XColor {
    color: XColor;
    color.red = cast(u16) r * 257;
    color.green = cast(u16) g * 257;
    color.blue = cast(u16) b * 257;
    color.flags = DoRed | DoGreen | DoBlue;

    return color;
}

// The width in pixels of `text` in `font`.
x_text_width :: (font: *XFontStruct, text: string) -> s32 {
    return XTextWidth(font, text.data, cast(s32) text.count);
}
