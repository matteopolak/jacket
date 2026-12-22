// test: only(.WINDOWS)
// WM_SETCURSOR packs the hit test in the low word of its lParam and the mouse message in the high word; the cursor is
// set over the client area whatever the high word holds. An integrated title bar reads a screen position with
// negative coordinates from WM_NCHITTEST.
#load "../module.jai";
WC :: #import "Window_Creation";

main :: () {
    begin_desktop_events();
    window := WC.create_window(320, 200, "cursor message test", 50, 100);

    assert(window != null);
    defer close_window(window);

    set_mouse_cursor(window, .HAND);
    WM_MOUSEMOVE_HTCLIENT :: 0x02000001;

    assert(set_client_cursor(window, WM_MOUSEMOVE_HTCLIENT));
    assert(set_client_cursor(window, 1));
    assert(set_client_cursor(window, 0x0201 << 16 | 1));
    assert(!set_client_cursor(window, WM_MOUSEMOVE_HTCLIENT + 1));
    assert(!set_client_cursor(window, 0x02000000));
    assert(desktop_window_proc(window, 0x0020, cast(W.WPARAM) window, WM_MOUSEMOVE_HTCLIENT) == 1);

    // MAKELPARAM(-10, -20) is the position (-10, -20) on a second monitor left of and above the primary one.
    negative := cast,no_check(W.LPARAM) ((cast(u64) cast,no_check(u16) -20 << 16) | cast(u64) cast,no_check(u16) -10);
    result := title_bar_hit_test(window, negative, (window: WT.Window_Type, x: float, y: float) -> Window_Hit {
        return .CLIENT;
    });

    assert(result != 0);
    forget_cursor(window);
}

//= exit 0
