// test: only(.LINUX)
// Ours: a window names itself the way window managers and automation read it: `_NET_WM_NAME` holds the
// title as UTF-8 (the old `WM_NAME` is Latin-1) and `_NET_WM_PID` the process that owns the window.
#import "Basic";
W :: #import "Window_Creation";
X :: #import "X11";
P :: #import "POSIX";

property :: (window: W.WT.Window_Type, name: string, kind: string) -> *u8, u64, s32 {
    display := X.x_global_display;
    actual: X.Atom;
    format: s32;
    count, after: u64;
    data: *u8;

    X.XGetWindowProperty(display, cast(X.Window) window, X.XInternAtom(display, temp_c_string(name), 0), 0, 4096, 0, X.XInternAtom(display, temp_c_string(kind), 0), *actual, *format, *count, *after, *data);

    return data, count, format;
}

main :: () {
    title := "Titre — 日本";
    window := W.create_window(200, 100, title);

    assert(window != W.WT.INVALID_WINDOW);

    data, count, format := property(window, "_NET_WM_NAME", "UTF8_STRING");

    assert(data != null && format == 8, "the window has no UTF-8 title");
    assert(count == cast(u64) title.count && string.{ cast(s64) count, data } == title, "the title reads back as %", string.{ cast(s64) count, data });
    X.XFree(data);

    data, count, format = property(window, "_NET_WM_PID", "CARDINAL");

    assert(data != null && format == 32 && count == 1, "the window does not name its process");
    assert(cast(s64) (cast(*u64) data).* == cast(s64) P.getpid(), "the window names process %", (cast(*u64) data).*);
    X.XFree(data);
}

//= exit 0
