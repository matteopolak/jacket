// The state and helpers that the X11 wrappers share, and the Xlib calls that the headers only define as macros.

#scope_file
libX11 :: #library,system "X11"; @native(external)
#scope_export

Drop_Info :: struct {
    data: [..] u8;
    x: int;
    y: int;

    return_type: Atom;
    return_action: Atom;

    user_typelist: [..] Atom;
    user_actions: [..] Atom;
}

X_Message_Box_Response :: enum {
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

X_Message_Box_Style :: enum {
    ST_ABORT_RETRY_IGNORE;
    ST_CANCEL_TRY_CONTINUE;
    ST_OK;
    ST_OK_CANCEL;
    ST_RETRY_CANCEL;
    ST_YES_NO;
    ST_YES_NO_CANCEL;
}

Xdnd_Context :: struct {
    stage := Xdnd_Stage.DROP_IDLE;

    dragging_version := 0;
    dragger_typelist: [..] Atom;
    dragger_window: Window;

    want_position := false;
    will_accept := false;

    rectangle: XRectangle;
    dropper_window: Window;
    dropper_toplevel: Window;
    root_window: Window;
    supported_action: Atom;
    desired_type: Atom;
    x: s32;
    y: s32;
    time: Time;
}

Xdnd_Stage :: enum {
    DROP_IDLE :: 0;
    DROP_CONVERTING :: 1;
    DROP_ENTERED :: 2;
}

_NET_WM_STATE_ADD :: 1;

_NET_WM_STATE_REMOVE :: 0;

_NET_WM_STATE_TOGGLE :: 2;

Bool :: s32;

Status :: s32;

XDND_VERSION :: 5;

x_global_display: *Display;

x_global_input_method: XIM;

x_global_input_context: XIC;

x_global_wm_delete_window: Atom;

x_global_wm_protocols: Atom;

x_global_net_wm_demands_attention: Atom;

x_global_net_wm_state: Atom;

x_global_net_wm_state_fullscreen: Atom;

x_global_xa_clipboard: Atom;

x_global_xa_utf8: Atom;

x_global_xa_targets: Atom;

x_global_xa_multiple: Atom;

x_global_xa_atom: Atom;

x_global_image_png: Atom;

x_global_image_bmp: Atom;

x_global_image_jpeg: Atom;

x_global_invisible_cursor: Cursor;

x_global_non_protocol_atom: Atom;

XdndEnter: Atom;

XdndPosition: Atom;

XdndStatus: Atom;

XdndTypeList: Atom;

XdndAware: Atom;

XdndActionMove: Atom;

XdndActionLink: Atom;

XdndActionCopy: Atom;

XdndDrop: Atom;

XdndLeave: Atom;

XdndFinished: Atom;

XdndSelection: Atom;

XdndProxy: Atom;

x_global_clipboard_buffer: struct {
    text_data: string;

    rgb_data: *u8;
    width: s32;
    height: s32;
    pitch: s32;
}

x_global_windows: [..] Window;

drop_info: Drop_Info;

x_global_xdnd_context: Xdnd_Context;

XDestroyImage :: (img: *XImage) #foreign libX11;

DefaultGC :: inline (display: *Display, scr: s32) -> GC {
    return XDefaultGC(display, scr);
}

DefaultRootWindow :: inline (display: *Display) -> Window {
    return XDefaultRootWindow(display);
}

DefaultScreen :: inline (display: *Display) -> s32 {
    return XDefaultScreen(display);
}

DefaultScreenOfDisplay :: inline (display: *Display) -> *Screen {
    return XDefaultScreenOfDisplay(display);
}

ScreenOfDisplay :: inline (display: *Display, scr: s32) -> *Screen {
    return XScreenOfDisplay(display, scr);
}

x_rgb_to_color :: (_r: u8, _g: u8, _b: u8) -> XColor {
    color: XColor;
    color.red = cast(u16) _r * 257;
    color.green = cast(u16) _g * 257;
    color.blue = cast(u16) _b * 257;
    color.flags = 7;

    return color;
}

x_textwidth :: (font: *XFontStruct, msg: string) -> s32 {
    return XTextWidth(font, msg.data, cast(s32) msg.count);
}
