// Monitors on Windows: `EnumDisplayMonitors`, with each monitor's DPI from shcore.
#scope_module

os_monitors :: () -> [..] Monitor {
    monitors: [..] Monitor;

    W.EnumDisplayMonitors(null, null, collect_monitor, cast(W.LPARAM) *monitors);

    return monitors;
}

collect_monitor :: (handle: W.HMONITOR, device: W.HDC, clip: W.LPRECT, data: W.LPARAM) -> W.WINBOOL #c_call {
    push_context,defer_pop;

    monitors := cast(*[..] Monitor) data;
    info: W.MONITORINFO;

    info.cbSize = size_of(W.MONITORINFO);

    if W.GetMonitorInfoW(handle, *info) == 0 return 1;

    dpi_x, dpi_y: u32;
    scale := 1.0;

    // MDT_EFFECTIVE_DPI is 0.
    if W.GetDpiForMonitor(handle, cast(W.MONITOR_DPI_TYPE) 0, *dpi_x, *dpi_y) == 0 && dpi_x > 0 scale = cast(float) dpi_x / 96.0;

    monitor: Monitor;

    monitor.x = info.rcMonitor.left;
    monitor.y = info.rcMonitor.top;
    monitor.width = info.rcMonitor.right - info.rcMonitor.left;
    monitor.height = info.rcMonitor.bottom - info.rcMonitor.top;
    monitor.work_x = info.rcWork.left;
    monitor.work_y = info.rcWork.top;
    monitor.work_width = info.rcWork.right - info.rcWork.left;
    monitor.work_height = info.rcWork.bottom - info.rcWork.top;
    monitor.scale = scale;
    monitor.primary = (info.dwFlags & W.MONITORINFOF_PRIMARY) != 0;
    array_add(monitors, monitor);

    return 1;
}

// `SetWindowPos` places the whole window, frame included. The frame is measured on the window itself: it depends on the
// monitor's scale, and a window with an integrated title bar has none.
os_set_window_rect :: (window: WT.Window_Type, x: int, y: int, width: int, height: int) {
    // Twice at most: the frame changes when the move takes the window to a monitor of another scale.
    for 1..2 {
        outer, client: W.RECT;
        origin: W.POINT;
        frame: W.RECT;

        // A minimized window has no drawing area to measure: the style says what it gets back.
        if W.IsIconic(window) || W.GetWindowRect(window, *outer) == 0 || W.GetClientRect(window, *client) == 0 || W.ClientToScreen(window, *origin) == 0 {
            style := cast(u32) W.GetWindowLongW(window, W.GWL_STYLE);
            extended := cast(u32) W.GetWindowLongW(window, W.GWL_EXSTYLE);

            W.AdjustWindowRectExForDpi(*frame, style, 0, extended, W.GetDpiForWindow(window));
        } else {
            frame.left = outer.left - origin.x;
            frame.top = outer.top - origin.y;
            frame.right = outer.right - origin.x - client.right;
            frame.bottom = outer.bottom - origin.y - client.bottom;
        }

        W.SetWindowPos(window, null, cast(s32) x + frame.left, cast(s32) y + frame.top, cast(s32) width + frame.right - frame.left, cast(s32) height + frame.bottom - frame.top, W.SWP_NOZORDER | W.SWP_NOACTIVATE);

        got_x, got_y, got_width, got_height, ok := Window_Queries.get_dimensions(window, false);
        if !ok || (got_x == x && got_y == y && got_width == width && got_height == height) break;
    }
}
