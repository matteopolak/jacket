// test: only(.WINDOWS) serial

// WM_DPICHANGED on a watched window becomes one scale event. The display's real scale cannot be changed from here, so
// the watch is told the window had another scale before and the message is sent as Windows sends it.

#load "../module.jai";
WC :: #import "Window_Creation";

WM_DPICHANGED :: 0x02E0;

dpi_message :: (window: W.HWND) {
    bounds: W.RECT;
    assert(W.GetWindowRect(window, *bounds) != 0);
    dpi := cast(u64) W.GetDpiForWindow(window);
    W.SendMessageW(window, WM_DPICHANGED, dpi | (dpi << 16), cast(s64) cast(*void) *bounds);
}

main :: () {
    window := WC.create_window(320, 200, "scale");

    assert(window != WT.INVALID_WINDOW);
    update_events();

    scale := get_pixel_scale(window);

    assert(scale >= 1);

    assert(watch_pixel_scale(window));
    assert(!watch_pixel_scale(window), "watching twice is harmless");
    update_events();
    assert(scale_events.count == 0);

    // Nothing changed, so there is nothing to report.
    dpi_message(window);
    update_events();
    assert(scale_events.count == 0);

    untrack_scale(window);
    assert(track_scale(window, scale + 1));
    dpi_message(window);
    dpi_message(window);
    update_events();
    assert(scale_events.count == 1 && scale_events[0].window == window && scale_events[0].scale == scale);
    update_events();
    assert(scale_events.count == 0);

    // A closed window is not reported.
    untrack_scale(window);
    assert(track_scale(window, scale + 1));
    dpi_message(window);
    close_window(window);
    update_events();
    assert(scale_events.count == 0 && watched_scales.count == 0);
}

// Ours: Extensions/Desktop scale events on Win32
//= exit 0
