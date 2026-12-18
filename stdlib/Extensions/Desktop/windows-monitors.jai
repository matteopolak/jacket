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

// `SetWindowPos` places the whole window, frame included, so the drawing area's rectangle is grown by the frame first.
os_set_window_rect :: (window: WT.Window_Type, x: int, y: int, width: int, height: int) {
    frame := W.RECT.{ cast(s32) x, cast(s32) y, cast(s32) (x + width), cast(s32) (y + height) };
    style := cast(u32) W.GetWindowLongW(window, W.GWL_STYLE);
    extended := cast(u32) W.GetWindowLongW(window, W.GWL_EXSTYLE);

    W.AdjustWindowRectEx(*frame, style, 0, extended);
    W.SetWindowPos(window, null, frame.left, frame.top, frame.right - frame.left, frame.bottom - frame.top, W.SWP_NOZORDER | W.SWP_NOACTIVATE);
}
