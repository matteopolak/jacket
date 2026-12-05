// Opens a window and returns it, or a null window when it could not be made.
//
// - width: in window units.
// - height: in window units.
// - window_name: the title.
// - window_x: where the top left corner goes, in screen units (or inside `parent`). Leave it at -1 on
//   macOS to centre the window and on Windows for the top left of the usable screen; Linux has no such
//   default and starts at 0.
// - window_y: the same for the vertical position.
// - parent: a window to put this one in. Null makes a top-level window.
// - background_color_rgb: red, green and blue from 0 to 1, shown before the first frame is drawn.
// - wanted_msaa: samples per pixel for smoothing edges. The default is the module parameter
//   `DEFAULT_MSAA`.
//
// ```jai,no_run
// window := create_window(800, 600, "My game");
// assert(window != WT.INVALID_WINDOW);
// ```
// Sources: [@tsoding-daily-2025-02-16-making-ui-jai, 0:03:14], [@konnortimmons1297/code_searcher, code_search.jai:539], [@irvingwash/pcompa, main.jai:299]
create_window :: (width: int, height: int, window_name: string, window_x := -1, window_y := -1, parent: Window_Type = null, background_color_rgb := DEFAULT_WINDOW_CREATION_COLOR, wanted_msaa := DEFAULT_MSAA) -> Windows.HWND {
    if width <= 0 || height <= 0 return null;

    // Must precede the first HWND. An embedding process may already own its DPI policy;
    // Windows refuses a second choice, in which case we preserve that policy.
    if !dpi_awareness_attempted {
        set_dpi_awareness(Windows.DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        dpi_awareness_attempted = true;
    }

    instance := Windows.GetModuleHandleW(null);
    if !instance return null;

    if !window_class_registered {
        color: u32;

        for channel: 0..2 {
            component := cast(u32) (background_color_rgb[channel] * 255);
            Basic.assert(component <= 255, "window background channels must lie in [0, 1]");
            color |= component << (channel * 8);
        }

        brush := Windows.CreateSolidBrush(color);
        if !brush return null;

        wc: Windows.WNDCLASSEXW;
        wc.cbSize = size_of(Windows.WNDCLASSEXW);
        wc.style = Windows.CS_OWNDC | Windows.CS_HREDRAW | Windows.CS_VREDRAW;
        wc.lpfnWndProc = Input.MyWindowProc;
        wc.hInstance = instance;
        wc.hCursor = Windows.LoadCursorW(null, cast(*u16) Windows.IDC_ARROW);
        wc.hbrBackground = brush;
        wc.lpszClassName = window_class_name.data;
        if Windows.RegisterClassExW(*wc) == 0 {
            error := win_get_last_error();

            Basic.assert(Windows.DeleteObject(brush) != 0, "window brush cleanup failed");
            // Module parameter instances share the process-wide native class.
            if error != ERROR_CLASS_ALREADY_EXISTS return null;

            existing: Windows.WNDCLASSEXW;
            existing.cbSize = size_of(Windows.WNDCLASSEXW);
            if win_get_class_info(instance, window_class_name.data, *existing) == 0 return null;
            if existing.lpfnWndProc != Input.MyWindowProc || (existing.style & Windows.CS_OWNDC) == 0 return null;
        }

        window_class_registered = true;
    }

    style := Styles.NORMAL_STYLE;
    if parent style = SECONDARY_WINDOW_STYLE;

    rect: Windows.RECT;
    rect.right = cast(s32) width;
    rect.bottom = cast(s32) height;
    if Windows.AdjustWindowRectEx(*rect, style, 0, 0) == 0 return null;

    if window_x == -1 || window_y == -1 {
        work: Windows.RECT;
        if Windows.SystemParametersInfoW(Windows.SPI_GETWORKAREA, 0, *work, 0) == 0 return null;
        if window_x == -1 window_x = work.left;
        if window_y == -1 window_y = work.top;
    }

    title := Text.to_utf16(window_name);

    defer Basic.free(title);
    if !title return null;

    window := Windows.CreateWindowExW(0, window_class_name.data, title, style, cast(s32) window_x, cast(s32) window_y, rect.right - rect.left, rect.bottom - rect.top, parent, null, instance, null);
    if !window return null;

    Windows.ShowWindow(window, Windows.SW_SHOW);

    return window;
}

// Switches the window between full screen and its normal size. Returns whether it worked and the new client
// size.
//
// - desire_fullscreen: true to go full screen on the monitor the window is on, false to go back.
// - saved: where the old position, size and styles are kept while full screen, to restore them on the way back.
//
// Returns false with a zero size when `hwnd` or `saved` is null or a window call fails.
//
// ```jai,no_run
// window := create_window(800, 600, "full screen");
// saved: Saved_Window_Info;
// ok, width, height := toggle_fullscreen(window, true, *saved);
// toggle_fullscreen(window, false, *saved);
// ```
// Sources: [@qiekn/enigmash, src/main.jai:83], [@thegag96/raspberry-jai, src/main.jai:28], [@jdiaz97/bombjai, src/core/main.jai:98]
toggle_fullscreen :: (hwnd: Windows.HWND, desire_fullscreen: bool, saved: *Saved_Window_Info) -> (success: bool, width: s32, height: s32) {
    if !hwnd || !saved return false, 0, 0;

    current := Windows.GetWindowLongW(hwnd, Windows.GWL_STYLE);
    fullscreen := (cast,force(u32) current & Windows.WS_POPUP) != 0;

    if fullscreen != desire_fullscreen {
        rect: Windows.RECT;
        style: s32;
        ex_style: s32;

        if desire_fullscreen {
            if Windows.GetWindowRect(hwnd, *saved.rect) == 0 return false, 0, 0;

            saved.style = current;
            saved.ex_style = Windows.GetWindowLongW(hwnd, Windows.GWL_EXSTYLE);
            monitor := Windows.MonitorFromWindow(hwnd, Windows.MONITOR_DEFAULTTONEAREST);
            info: Windows.MONITORINFO;
            info.cbSize = size_of(Windows.MONITORINFO);
            if !monitor || Windows.GetMonitorInfoW(monitor, *info) == 0 return false, 0, 0;

            rect = info.rcMonitor;
            style = cast,force(s32) Styles.FULL_SCREEN_STYLE;
        } else {
            rect = saved.rect;
            style = saved.style;
            ex_style = saved.ex_style;
        }

        win_set_last_error(0);
        old := Windows.SetWindowLongW(hwnd, Windows.GWL_STYLE, style);
        if old == 0 && win_get_last_error() != 0 return false, 0, 0;

        win_set_last_error(0);
        old = Windows.SetWindowLongW(hwnd, Windows.GWL_EXSTYLE, ex_style);
        if old == 0 && win_get_last_error() != 0 return false, 0, 0;
        if Windows.SetWindowPos(hwnd, null, rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, Windows.SWP_NOZORDER | Windows.SWP_NOACTIVATE | Windows.SWP_FRAMECHANGED) == 0 return false, 0, 0;
    }

    _, _, w, h, ok := get_dimensions(hwnd, false);

    return ok, w, h;
}

#scope_module
kernel32 :: #library,system "kernel32"; @native(external)
win_set_last_error :: (value: u32) #foreign kernel32 "SetLastError";

win_get_last_error :: () -> u32 #foreign kernel32 "GetLastError";
user32 :: #library,system "user32"; @native(external)
win_get_class_info :: (instance: Windows.HINSTANCE, name: *u16, info: *Windows.WNDCLASSEXW) -> s32 #foreign user32 "GetClassInfoExW";

Basic :: #import "Basic";
Input :: #import "Input";
Text :: #import "internal/files/windows-text";

window_class_registered := false;
window_class_name := u16.[67, 108, 101, 97, 110, 114, 111, 111, 109, 87, 105, 110, 100, 111, 119, 0];

#scope_file

ERROR_CLASS_ALREADY_EXISTS :: 1410;

#scope_module
dpi_awareness_attempted := false;
set_dpi_awareness :: (value: Windows.DPI_AWARENESS_CONTEXT) -> s32 #foreign user32 "SetProcessDpiAwarenessContext";
