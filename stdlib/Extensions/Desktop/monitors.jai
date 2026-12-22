// Monitors and window geometry. Positions and sizes are in the window system's own units (pixels
// on Windows and Linux, points on macOS), the same units `Window_Creation.get_dimensions` uses,
// with the origin at the top left of the primary monitor and y growing downwards.

// One monitor.
//
// ```jai
// monitor := Monitor.{ x = 0, y = 0, width = 1920, height = 1080, work_x = 0, work_y = 24, work_width = 1920, work_height = 1056, scale = 1, primary = true };
// assert(monitor.work_height < monitor.height);
// ```
Monitor :: struct {
    x: int; // the monitor's rectangle on the screen
    y: int;
    width: int;
    height: int;
    work_x: int; // the part not covered by panels, the taskbar or the menu bar
    work_y: int;
    work_width: int;
    work_height: int;
    scale: float = 1; // as `get_pixel_scale` reports it for a window there
    primary: bool;
}

// The monitors that are on, the primary one first. The array is allocated: release it with
// `array_free`. It is empty when there is no display connection. On Linux the monitors come from
// XRandR when the system has it, else the whole screen is one monitor; its work area is the
// window manager's `_NET_WORKAREA` when it publishes one.
//
// ```jai,no_run
// monitors := get_monitors();
// defer array_free(monitors);
// for monitors print("% x % at %, %\n", it.width, it.height, it.x, it.y);
// ```
get_monitors :: () -> [..] Monitor {
    monitors := os_monitors();

    // The primary monitor first, whatever order the system lists them in.
    for monitors {
        if it.primary && it_index > 0 {
            first := monitors[0];
            monitors[0] = it;
            monitors[it_index] = first;
            break;
        }
    }

    return monitors;
}

// The monitor that contains a point, or null when it is off every monitor. Pass the array
// `get_monitors` gave; the result points into it.
//
// - monitors: the monitors to look through.
// - x: horizontal position on the screen.
// - y: vertical position on the screen.
//
// ```jai
// monitors := Monitor.[
//     .{ x = 0, y = 0, width = 1920, height = 1080, primary = true },
//     .{ x = 1920, y = 0, width = 1280, height = 720 },
// ];
// assert(monitor_at(monitors, 2000, 100) == *monitors[1]);
// assert(monitor_at(monitors, -5, 0) == null);
// ```
monitor_at :: (monitors: [] Monitor, x: int, y: int) -> *Monitor {
    for *monitors {
        if x >= it.x && y >= it.y && x < it.x + it.width && y < it.y + it.height return it;
    }

    return null;
}

// The size to open a window at when the program would like `width` by `height`. Under gamescope,
// which the Steam Deck's game mode runs programs in, it is the whole screen: one window shows at a
// time, and any other size is scaled to fit. Elsewhere it is the wanted size, cut down to the
// primary monitor's work area. Without a display it is the wanted size.
//
// ```jai,no_run
// #import "Window_Creation";
//
// width, height := fit_window_size(1600, 900);
// window := create_window(width, height, "Editor");
// ```
fit_window_size :: (width: int, height: int) -> width: int, height: int {
    monitors := get_monitors();

    defer array_free(monitors);

    if !monitors.count return width, height;

    screen := monitors[0];

    if under_gamescope() return screen.width, screen.height;

    return min(width, screen.work_width), min(height, screen.work_height);
}

// Where a window's drawing area is on the screen: `x, y, width, height, ok`.
//
// - window: a window made by `Window_Creation`.
//
// ```jai,no_run
// #import "Window_Creation";
// window := create_window(800, 600, "geometry");
// x, y, width, height, ok := get_window_rect(window);
// assert(ok && width > 0);
// ```
get_window_rect :: (window: WT.Window_Type) -> x: int, y: int, width: int, height: int, ok: bool {
    x, y, width, height, ok := Window_Queries.get_dimensions(window, false);

    return x, y, width, height, ok;
}

// Move and resize a window's drawing area, as the window system allows. Window managers may
// adjust or delay it: read `get_window_rect` after the next `update_events` for the result.
//
// - window: a window made by `Window_Creation`.
// - x: the drawing area's left edge on the screen.
// - y: its top edge.
// - width: its width. At least 1.
// - height: its height. At least 1.
//
// ```jai,no_run
// #import "Window_Creation";
// window := create_window(800, 600, "geometry");
// set_window_rect(window, 100, 100, 640, 480);
// ```
set_window_rect :: (window: WT.Window_Type, x: int, y: int, width: int, height: int) {
    if window == WT.INVALID_WINDOW return;

    os_set_window_rect(window, x, y, max(width, 1), max(height, 1));
}

#scope_module
Window_Queries :: #import "Window_Creation";

under_gamescope :: () -> bool {
    #if OS == .LINUX {
        value, _ := Env.read_variable("GAMESCOPE_WAYLAND_DISPLAY");

        return value.count > 0;
    } else {
        return false;
    }
}

#if OS == .LINUX {
    Env :: #import "internal/environment";
}

// A work area that is the whole monitor, for a system that does not say otherwise.
whole_work_area :: (monitor: *Monitor) {
    monitor.work_x = monitor.x;
    monitor.work_y = monitor.y;
    monitor.work_width = monitor.width;
    monitor.work_height = monitor.height;
}

// Shrink `monitor`'s work area to its overlap with the rectangle `x`, `y`, `width`, `height`.
clip_work_area :: (monitor: *Monitor, x: int, y: int, width: int, height: int) {
    left := max(monitor.x, x);
    top := max(monitor.y, y);
    right := min(monitor.x + monitor.width, x + width);
    bottom := min(monitor.y + monitor.height, y + height);

    if right <= left || bottom <= top {
        whole_work_area(monitor);
        return;
    }

    monitor.work_x = left;
    monitor.work_y = top;
    monitor.work_width = right - left;
    monitor.work_height = bottom - top;
}
