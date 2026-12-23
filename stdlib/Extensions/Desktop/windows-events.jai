#scope_module
Window_Hook :: struct {
    window: W.HWND;
    previous: W.WNDPROC;
    enabled: bool;
    hit: Window_Hit_Proc; // set when the window draws its own title bar
}

window_hooks: [..] Window_Hook;

install_window_hook :: (window: W.HWND) -> *Window_Hook {
    for *hook: window_hooks if hook.window == window return hook;
    if !window return null;

    previous := cast(W.WNDPROC) W.SetWindowLongPtrW(window, .GWLP_WNDPROC, cast(s64) cast(*void) desktop_window_proc);
    if !previous return null;
    if !window_hooks.allocator.proc window_hooks.allocator = context.default_allocator;

    array_add(*window_hooks, .{ window = window, previous = previous });

    return *window_hooks[window_hooks.count - 1];
}

remove_window_hook :: (window: W.HWND) {
    for window_hooks if it.window == window {
        W.SetWindowLongPtrW(window, .GWLP_WNDPROC, cast(s64) cast(*void) it.previous);
        remove it;
        break;
    }

    if !window_hooks.count {
        array_free(window_hooks);
        window_hooks = type_of(window_hooks).{};
    }
}

close_native_window :: (window: W.HWND) {
    // Input's procedure announces the close from WM_DESTROY.
    W.DestroyWindow(window);
}

pump_windows :: () {
    I.input_per_frame_event_and_flag_update();
    message: W.MSG;
    while W.PeekMessageW(*message, null, 0, 0, W.PM_REMOVE) != 0 {
        if message.message == W.WM_QUIT {
            if !I.events_this_frame.allocator.proc I.events_this_frame.allocator = context.default_allocator;
            array_add(*I.events_this_frame, .{ type = .QUIT });
            continue;
        }

        if translate_accelerator(*message) continue;

        W.TranslateMessage(*message);
        W.DispatchMessageW(*message);
    }
}

// Blocks until a message is waiting for the thread or `seconds` have passed. Returns whether one is.
wait_windows :: (seconds: float64) -> bool {
    QS_ALLINPUT :: 0x04FF;
    MWMO_INPUTAVAILABLE :: 0x0004;
    WAIT_OBJECT_0 :: 0;

    return W.MsgWaitForMultipleObjectsEx(0, null, cast(u32) clamp(seconds * 1000 + 0.999, 1, 1000), QS_ALLINPUT, MWMO_INPUTAVAILABLE) == WAIT_OBJECT_0;
}

desktop_window_proc :: (window: W.HWND, message: u32, wparam: W.WPARAM, lparam: W.LPARAM) -> s64 #c_call {
    push_context,defer_pop;
    previous: W.WNDPROC;
    enabled := false;
    title_hit: Window_Hit_Proc;

    for hook: window_hooks if hook.window == window {
        previous = hook.previous;
        enabled = hook.enabled;
        title_hit = hook.hit;
        break;
    }

    if message == 0x0111 && menu_command(window, wparam, lparam) return 0;

    // WM_INITMENUPOPUP: a menu is about to open.
    if message == 0x0117 for menu: menus if menu.window == window refresh_enabled(menu, cast(W.HMENU) wparam);

    // WM_DPICHANGED: the window now sits on a monitor with another DPI. The window's own procedure still resizes it.
    if message == 0x02E0 scale_changed(window, Scale.get_pixel_scale(window));

    if enabled && message == W.WM_IME_COMPOSITION {
        if (lparam & 0x800) != 0 queue_composition(window, read_text(window, 0x800), true, false);

        if (lparam & (8 | 0x80)) != 0 {
            text := read_text(window, 8);
            queue_composition(window, text, false, false, cursor_offset(window, text));
        }

        return 0;
    }

    if enabled && message == W.WM_IME_ENDCOMPOSITION {
        queue_composition(window, "", false, true);
        return 0;
    }

    if title_hit {
        // WM_NCCALCSIZE: the whole window is client area.
        if message == 0x0083 && wparam != 0 return title_bar_client_size(window, lparam);

        // WM_NCHITTEST
        if message == 0x0084 return title_bar_hit_test(window, lparam, title_hit);

        // WM_NCLBUTTONDOWN and WM_NCLBUTTONUP on the maximize button: the program's own button takes the press.
        if (message == 0x00A1 || message == 0x00A2) && wparam == 9 {
            if Input_Hooks.left_button Input_Hooks.left_button(window, message == 0x00A1);
            return 0;
        }
    }

    // WM_SETCURSOR
    if message == 0x0020 && set_client_cursor(window, lparam) return 1;

    if message == W.WM_NCDESTROY {
        forget_cursor(window);
        remove_window_hook(window);
    }

    return W.CallWindowProcW(previous, window, message, wparam, lparam);
}
