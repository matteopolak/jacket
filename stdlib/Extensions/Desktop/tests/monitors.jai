// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs a native desktop, which Android, iOS and wasm do not have")

#load "../module.jai";
#if OS == .LINUX #import "POSIX";

main :: () {
    monitors := Monitor.[
        .{ x = 0, y = 0, width = 1920, height = 1080, primary = true },
        .{ x = 1920, y = -200, width = 1280, height = 720, scale = 2 },
    ];

    // A point belongs to the monitor whose rectangle holds it; the edges are half open.
    assert(monitor_at(monitors, 0, 0) == *monitors[0]);
    assert(monitor_at(monitors, 1919, 1079) == *monitors[0]);
    assert(monitor_at(monitors, 1920, 0) == *monitors[1]);
    assert(monitor_at(monitors, 2000, -200) == *monitors[1]);
    assert(monitor_at(monitors, 2000, 520) == null);
    assert(monitor_at(monitors, -1, 0) == null);

    // The work area is the monitor shrunk to what the panels leave.
    monitor := monitors[0];

    whole_work_area(*monitor);
    assert(monitor.work_width == 1920 && monitor.work_height == 1080);
    clip_work_area(*monitor, 0, 28, 5000, 5000);
    assert(monitor.work_x == 0 && monitor.work_y == 28 && monitor.work_width == 1920 && monitor.work_height == 1052);

    // An area that misses the monitor entirely leaves the whole monitor usable.
    clip_work_area(*monitor, 4000, 4000, 100, 100);
    assert(monitor.work_height == 1080);

    // Whatever the system has, the primary monitor comes first and every monitor has a size.
    found := get_monitors();

    defer array_free(found);

    for found assert(it.width > 0 && it.height > 0 && it.work_width > 0 && it.scale >= 1);
    if found.count assert(found[0].primary);
    for found if it_index > 0 assert(!it.primary);

    // A window the screen holds opens at the size asked for; a larger one is cut down to the work
    // area. Without a display there is nothing to fit to.
    width, height := fit_window_size(100, 80);

    assert(width == 100 && height == 80);
    width, height = fit_window_size(100000, 100000);
    if found.count assert(width == found[0].work_width && height == found[0].work_height);
    else assert(width == 100000 && height == 100000);

    // Under gamescope (the Steam Deck's game mode) one window fills the screen, whatever its size.
    #if OS == .LINUX {
        setenv("GAMESCOPE_WAYLAND_DISPLAY", "gamescope-0", 1);
        width, height = fit_window_size(100, 80);
        if found.count assert(width == found[0].width && height == found[0].height);
        else assert(width == 100 && height == 80);
    }

    // A null window does nothing.
    set_window_rect(WT.INVALID_WINDOW, 1, 2, 3, 4);
}

//= exit 0
