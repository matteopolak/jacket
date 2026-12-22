#scope_module
// The window answers WM_SETCURSOR over its client area with the cursor `set_mouse_cursor` chose; the system asks again
// on every pointer move.
apply_cursor :: (window: W.HWND, cursor: Mouse_Cursor) {
    install_window_hook(window);
    W.SetCursor(cursor_handle(cursor));
}

cursor_handle :: (cursor: Mouse_Cursor) -> W.HCURSOR {
    id: *u16;

    if #complete cursor == {
        case .ARROW; id = W.IDC_ARROW;
        case .TEXT; id = W.IDC_IBEAM;
        case .RESIZE_HORIZONTAL; id = W.IDC_SIZEWE;
        case .RESIZE_VERTICAL; id = W.IDC_SIZENS;
        case .HAND; id = W.IDC_HAND;
    }

    return W.LoadCursorW(null, id);
}

HTCLIENT :: 1;

// WM_SETCURSOR with the pointer over the client area (hit test HTCLIENT). True when the cursor was set.
set_client_cursor :: (window: W.HWND, lparam: W.LPARAM) -> bool {
    // The hit test is the low word; the high word holds the mouse message.
    if Native_Fields.low_word(cast,no_check(u64) lparam) != HTCLIENT return false;

    for window_cursors if it.window == window {
        W.SetCursor(cursor_handle(it.cursor));
        return true;
    }

    return false;
}
