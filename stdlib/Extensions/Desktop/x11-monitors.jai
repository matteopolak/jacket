// Monitors on X11: XRandR's monitor list when libXrandr can be loaded, else the root window as one
// monitor. libXrandr is looked up when asked, so programs run where it is not installed.
#scope_module
Dynamic :: #import "internal/bindings/posix/dynamic-loading";

// `XRRMonitorInfo` from `X11/extensions/Xrandr.h`.
Randr_Monitor :: struct {
    name: u64;
    primary: s32;
    automatic: s32;
    output_count: s32;
    x: s32;
    y: s32;
    width: s32;
    height: s32;
    width_mm: s32;
    height_mm: s32;
    outputs: *u64;
}

Randr_Get_Monitors :: #type (display: *X11.Display, window: X11.Window, active: s32, count: *s32) -> *Randr_Monitor #c_call;
Randr_Free_Monitors :: #type (monitors: *Randr_Monitor) #c_call;

os_monitors :: () -> [..] Monitor {
    monitors: [..] Monitor;
    display := Connection.get_display();

    if !display return monitors;

    root := X11.XDefaultRootWindow(display);
    scale := Scale.get_pixel_scale(root);

    randr_monitors(display, root, scale, *monitors);

    if !monitors.count {
        attributes: X11.XWindowAttributes;

        if X11.XGetWindowAttributes(display, root, *attributes) == 0 return monitors;

        screen := Monitor.{ x = 0, y = 0, width = attributes.width, height = attributes.height, scale = scale, primary = true };

        whole_work_area(*screen);
        array_add(*monitors, screen);
    }

    area, has_area := work_area(display, root);

    for *monitors {
        whole_work_area(it);
        if has_area clip_work_area(it, area[0], area[1], area[2], area[3]);
    }

    return monitors;
}

randr_monitors :: (display: *X11.Display, root: X11.Window, scale: float, monitors: *[..] Monitor) {
    library := Dynamic.dlopen("libXrandr.so.2".data, Dynamic.RTLD_LAZY);

    if !library return;

    get_monitors := cast(Randr_Get_Monitors) Dynamic.dlsym(library, "XRRGetMonitors".data);
    free_monitors := cast(Randr_Free_Monitors) Dynamic.dlsym(library, "XRRFreeMonitors".data);

    if !get_monitors || !free_monitors return;

    count: s32;
    list := get_monitors(display, root, 1, *count);

    if !list return;

    for 0..count - 1 {
        info := list[it];

        array_add(monitors, .{ x = info.x, y = info.y, width = info.width, height = info.height, scale = scale, primary = info.primary != 0 });
    }

    free_monitors(list);

    // Some servers report no primary: the one at the origin is the nearest thing to one.
    has_primary := false;

    for monitors.* if it.primary has_primary = true;

    if !has_primary && monitors.count {
        monitors.*[0].primary = true;

        for monitors.* if it.x == 0 && it.y == 0 {
            monitors.*[0].primary = false;
            monitors.*[it_index].primary = true;
            break;
        }
    }
}

// The window manager's usable area of the first desktop: `x, y, width, height`.
work_area :: (display: *X11.Display, root: X11.Window) -> [4] int, bool {
    result: [4] int;
    property := X11.XInternAtom(display, "_NET_WORKAREA", 1);

    if !property return result, false;

    actual: X11.Atom;
    format: s32;
    count, remaining: X11.Atom; // C's `unsigned long`.
    bytes: *u8;

    if X11.XGetWindowProperty(display, root, property, 0, 4, 0, X11.XA_CARDINAL, *actual, *format, *count, *remaining, *bytes) != 0 return result, false;

    defer if bytes X11.XFree(bytes);

    if actual != X11.XA_CARDINAL || format != 32 || count < 4 return result, false;

    // Xlib hands 32 bit properties over as longs.
    values := cast(*s64) bytes;

    for 0..3 result[it] = cast(int) values[it];

    return result, true;
}

os_set_window_rect :: (window: WT.Window_Type, x: int, y: int, width: int, height: int) {
    display := Connection.get_display();

    if !display return;

    X11.XMoveResizeWindow(display, window, cast(s32) x, cast(s32) y, cast(u32) width, cast(u32) height);
    X11.XFlush(display);
}
