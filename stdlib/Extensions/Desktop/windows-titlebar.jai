#scope_module
// The frame goes into the client area (WM_NCCALCSIZE leaves it all to the program), the program answers WM_NCHITTEST
// for dragging, and the window keeps its style so Windows still draws the shadow and takes the resize edges.
TITLE_HEIGHT :: 32.0;
CONTROLS_WIDTH :: 138.0; // three buttons of 46 points

integrate_title_bar :: (window: W.HWND, hit: Window_Hit_Proc) -> Title_Insets {
    hook := install_window_hook(window);

    if !hook return .{};

    hook.hit = hit;

    // One pixel of frame in the client area keeps the shadow.
    margins := W.MARGINS.{ cxLeftWidth = 0, cxRightWidth = 0, cyTopHeight = 1, cyBottomHeight = 0 };

    W.DwmExtendFrameIntoClientArea(window, *margins);
    // SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED
    W.SetWindowPos(window, null, 0, 0, 0, 0, 0x0037);

    return .{ height = TITLE_HEIGHT, left = 0, right = CONTROLS_WIDTH };
}

perform_window_action :: (window: W.HWND, action: Window_Action) {
    if #complete action == {
        case .MINIMIZE; W.ShowWindow(window, 6); // SW_MINIMIZE
        case .TOGGLE_MAXIMIZE; W.ShowWindow(window, ifx W.IsZoomed(window) != 0 then cast(s32) 9 else 3); // SW_RESTORE, SW_MAXIMIZE
        case .CLOSE; W.PostMessageW(window, 0x0010, 0, 0); // WM_CLOSE
    }
}

forget_title_bar :: (window: W.HWND) {}

// The width of the sizing frame at the window's DPI.
frame_thickness :: (window: W.HWND) -> s32 {
    dpi := W.GetDpiForWindow(window);

    return W.GetSystemMetricsForDpi(.SM_CXFRAME, dpi) + W.GetSystemMetricsForDpi(.SM_CXPADDEDBORDER, dpi);
}

// A maximized window overhangs the screen by its frame; keep the content on the screen.
title_bar_client_size :: (window: W.HWND, lparam: W.LPARAM) -> s64 {
    if W.IsZoomed(window) != 0 {
        params := cast(*W.NCCALCSIZE_PARAMS) lparam;
        frame := frame_thickness(window);

        params.rgrc[0].left += frame;
        params.rgrc[0].right -= frame;
        params.rgrc[0].top += frame;
        params.rgrc[0].bottom -= frame;
    }

    return 0;
}

title_bar_hit_test :: (window: W.HWND, lparam: W.LPARAM, hit: Window_Hit_Proc) -> s64 {
    packed := cast,no_check(u64) lparam;
    point := W.POINT.{ Native_Fields.signed_word(packed), Native_Fields.high_signed_word(packed) };
    client: W.RECT;

    W.ScreenToClient(window, *point);
    W.GetClientRect(window, *client);

    border := 0.0;

    if W.IsZoomed(window) == 0 border = cast(float) frame_thickness(window);

    x := cast(float) point.x;
    y := cast(float) point.y;
    region := resolve_window_hit(cast(float) client.right, cast(float) client.bottom, border, x, y, hit(window, x, y));

    if #complete region == {
        case .CLIENT; return 1; // HTCLIENT
        case .CAPTION; return 2; // HTCAPTION
        case .MINIMIZE; return 1; // the program handles the click
        case .MAXIMIZE; return 9; // HTMAXBUTTON, for the snap layouts
        case .CLOSE; return 1;
        case .LEFT; return 10; // HTLEFT
        case .RIGHT; return 11;
        case .TOP; return 12;
        case .TOP_LEFT; return 13;
        case .TOP_RIGHT; return 14;
        case .BOTTOM; return 15;
        case .BOTTOM_LEFT; return 16;
        case .BOTTOM_RIGHT; return 17;
    }

    return 1;
}

current_title_insets :: (window: W.HWND) -> Title_Insets {
    for window_hooks if it.window == window && it.hit return .{ height = TITLE_HEIGHT, left = 0, right = CONTROLS_WIDTH };
    return .{};
}
