// Tells the library whether the program manages the mouse cursor itself.
// Sources: [@valignatev/hitboxer, ui.jai:733], [@qiekn/mewlife, modules/imgui_sgpu/input.jai:129], [@52gearsent-svg/focus, src/pointer_image.jai:136]
set_custom_cursor_handling :: (is_custom: bool) {
    custom_cursor = is_custom;
}

// Collects the events of all windows into `events_this_frame` and the button states. Call once per frame.
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:558], [@irvingwash/pcompa, main.jai:210], [@arjenwitteveen/jai-midi, examples/keys.jai:86]
update_window_events :: () {
    Hooks.left_button = left_button;
    input_per_frame_event_and_flag_update();
    message: MSG;
    while PeekMessageW(*message, null, 0, 0, PM_REMOVE) != 0 {
        if message.message == WM_QUIT {
            event: Event;
            event.type = .QUIT;
            add_to_frame(*events_this_frame, event);
            continue;
        }

        TranslateMessage(*message);
        DispatchMessageW(*message);
    }
}

// The window procedure behind every window; it turns Win32 messages into events.
// Sources: [@luisthiamnye/butterytaskbar2, config.jai:128], [@qiekn/mewlife, modules/imgui_sgpu/input.jai:227], [@farzher/clipman, src/stuff.jai:34]
MyWindowProc :: (hwnd: HWND, message: u32, wParam: WPARAM, lParam: LPARAM) -> s64 #c_call {
    push_context,defer_pop;

    if message == WM_CREATE {
        if !Devices.open(hwnd) return -1;
        return 0;
    }

    if message == WM_NCDESTROY {
        Devices.close(hwnd);
        forget_pointer(hwnd);
    }

    if message == WM_DEVICECHANGE {
        if Devices.decode(wParam, cast(*DEV_BROADCAST_HDR) lParam, Devices.on_change) return 1;
    }

    if message == WM_MOUSEMOVE {
        bits := cast(u64) (lParam & 0xffffffff);
        x := Native_Fields.signed_word(bits);
        y := Native_Fields.high_signed_word(bits);

        record_pointer(hwnd, x, y);
        windows_mouse_modifiers(wParam);

        return 0;
    }

    if message == WM_MOUSEWHEEL || message == WM_MOUSEHWHEEL {
        // Native signed high word, independent of all other WPARAM bits.
        delta := Native_Fields.high_signed_word(wParam);
        event: Event;
        event.type = .MOUSE_WHEEL;
        event.window = hwnd;
        event.wheel_delta = delta;
        event.typical_wheel_delta = WINDOWS_WHEEL_NOTCH;
        event.modifier_flags = windows_mouse_modifiers(wParam);

        if message == WM_MOUSEHWHEEL mouse_wheel_delta.horizontal += delta;

        if message == WM_MOUSEWHEEL {
            mouse_delta_z += delta;
            mouse_wheel_delta.vertical += delta;
            if delta > 0 event.key_code = .MOUSE_WHEEL_UP;
            if delta < 0 event.key_code = .MOUSE_WHEEL_DOWN;
        }

        // Horizontal messages retain their signed delta. The Event
        // has no axis field; UNKNOWN avoids misreporting a vertical direction.
        add_to_frame(*events_this_frame, event);

        return 0;
    }

    if message == WM_KEYDOWN || message == WM_SYSKEYDOWN || message == WM_KEYUP || message == WM_SYSKEYUP {
        down := message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
        code := get_key_code(wParam);

        if code != .UNKNOWN emit_windows_button(hwnd, code, down, (lParam & (1 << 30)) != 0 && down);
        // Preserve native system-key actions, such as Alt+F4.
        if message == WM_SYSKEYDOWN || message == WM_SYSKEYUP return DefWindowProcW(hwnd, message, wParam, lParam);

        return 0;
    }

    if message == WM_CHAR {
        // UTF-16: a character beyond the first 65536, such as an emoji, comes as two messages. Ctrl+Backspace
        // sends DEL, which is no text.
        unit := cast(u32) wParam;

        if unit >= 0xD800 && unit <= 0xDBFF {
            high_surrogate = unit;
        } else if unit >= 0xDC00 && unit <= 0xDFFF {
            if high_surrogate emit_windows_text(hwnd, 0x10000 + ((high_surrogate - 0xD800) << 10) + (unit - 0xDC00));
            high_surrogate = 0;
        } else if unit > 31 && unit != 127 {
            emit_windows_text(hwnd, unit);
        }

        return 0;
    }

    if message == WM_SETFOCUS || message == WM_KILLFOCUS {
        input_application_has_focus = message == WM_SETFOCUS;
        event: Event;
        event.type = .WINDOW;
        event.window = hwnd;
        event.window_event_type = .LOST_FOCUS;
        if input_application_has_focus event.window_event_type = .GAINED_FOCUS;

        add_to_frame(*events_this_frame, event);

        if !input_application_has_focus {
            reset_pointer(hwnd);

            // Release held keys on focus loss; otherwise a missed native key-up
            // would leave the application stuck in a pressed state.
            for state, index: input_button_states {
                if state & .DOWN && follows_focus(cast(Key_Code) index) emit_windows_button(hwnd, cast(Key_Code) index, false, false);
            }

        }

        return 0;
    }

    // WM_DPICHANGED supplies an outer rectangle in device pixels. Applying it
    // produces the usual WM_SIZE record; Input has no separate scale event.
    if message == 0x02e0 {
        suggested := cast(*RECT) lParam;
        if suggested SetWindowPos(hwnd, null, suggested.left, suggested.top, suggested.right - suggested.left, suggested.bottom - suggested.top, SWP_NOZORDER | SWP_NOACTIVATE);
        return 0;
    }

    if message == WM_SIZE {
        window_minimized = wParam == SIZE_MINIMIZED;
        bits := cast(u64) (lParam & 0xffffffff);
        add_resize_record(hwnd, cast(s32) (bits & 0xffff), cast(s32) ((bits >> 16) & 0xffff));
        return 0;
    }

    if message == WM_MOVE {
        reset_pointer(hwnd);
        bits := cast(u64) (lParam & 0xffffffff);
        add_to_frame(*move_records, Window_Move_Record.{ hwnd, Native_Fields.signed_word(bits), Native_Fields.high_signed_word(bits) });
        return 0;
    }

    if message == WM_DESTROY Window_Lifecycle.notify_closed(hwnd);

    // Alt or F10 pressed on its own moves to the menu bar. In a window without one it would open the window's own menu,
    // which holds the program and takes the keys that follow: a `c` closes the window. Alt+Space, which opens that menu
    // on purpose, has its character in `lParam`.
    if message == WM_SYSCOMMAND && (wParam & 0xfff0) == SC_KEYMENU && !lParam && !GetMenu(hwnd) return 0;

    if message == WM_CLOSE {
        event: Event;
        event.type = .QUIT;
        event.window = hwnd;
        add_to_frame(*events_this_frame, event);

        return 0;
    }

    if message == WM_SETCURSOR && custom_cursor return 1;

    if message == WM_LBUTTONDOWN || message == WM_LBUTTONUP {
        emit_windows_button(hwnd, .MOUSE_BUTTON_LEFT, message == WM_LBUTTONDOWN, false, windows_mouse_modifiers(wParam));
        capture_while_held(hwnd, message == WM_LBUTTONDOWN, wParam);
        return 0;
    }

    if message == WM_RBUTTONDOWN || message == WM_RBUTTONUP {
        emit_windows_button(hwnd, .MOUSE_BUTTON_RIGHT, message == WM_RBUTTONDOWN, false, windows_mouse_modifiers(wParam));
        capture_while_held(hwnd, message == WM_RBUTTONDOWN, wParam);
        return 0;
    }

    if message == WM_MBUTTONDOWN || message == WM_MBUTTONUP {
        emit_windows_button(hwnd, .MOUSE_BUTTON_MIDDLE, message == WM_MBUTTONDOWN, false, windows_mouse_modifiers(wParam));
        capture_while_held(hwnd, message == WM_MBUTTONDOWN, wParam);
        return 0;
    }

    if message == WM_XBUTTONDOWN || message == WM_XBUTTONUP {
        code := Key_Code.MOUSE_BUTTON_EXTRA_1;
        if ((wParam >> 16) & 0xffff) == 2 code = .MOUSE_BUTTON_EXTRA_2;

        emit_windows_button(hwnd, code, message == WM_XBUTTONDOWN, false, windows_mouse_modifiers(wParam));
        capture_while_held(hwnd, message == WM_XBUTTONDOWN, wParam);

        return 1;
    }

    // Another window took the mouse, so the releases will go there.
    // `SetCapture` on the window that has it may name that window itself, which took nothing.
    if message == WM_CAPTURECHANGED && cast(HWND) lParam != hwnd {
        for code: Key_Code.[.MOUSE_BUTTON_LEFT, .MOUSE_BUTTON_RIGHT, .MOUSE_BUTTON_MIDDLE, .MOUSE_BUTTON_EXTRA_1, .MOUSE_BUTTON_EXTRA_2] {
            if input_button_states[cast(int) code] & .DOWN emit_windows_button(hwnd, code, false, false);
        }

        return 0;
    }

    return DefWindowProcW(hwnd, message, wParam, lParam);
}

#scope_module
Native_Fields :: #import "internal/input/native-fields";
Hooks :: #import "internal/input/windows-hooks";
Window_Lifecycle :: #import "internal/window/lifecycle";
Devices :: #import "internal/input/windows-devices";

custom_cursor := false;
high_surrogate: u32; // the first half of a character, until `WM_CHAR` brings the second

// A window keeps the mouse while a button pressed in it is held, so that a release outside it, which ends a drag,
// still arrives. The low bits of a mouse message's `wParam` name the buttons held after it.
capture_while_held :: (hwnd: HWND, down: bool, wParam: WPARAM) {
    MK_BUTTONS :: 0x1 | 0x2 | 0x10 | 0x20 | 0x40;

    if down SetCapture(hwnd);
    else if !(wParam & MK_BUTTONS) ReleaseCapture();
}

Pointer_Record :: struct {
    window: HWND;
    x, y: s32;
    positioned: bool;
}

pointer_records: [..] Pointer_Record;

record_pointer :: (window: HWND, x: s32, y: s32) {
    for *entry: pointer_records if entry.window == window {
        if entry.positioned {
            mouse_delta_x += cast(int) x - entry.x;
            mouse_delta_y += cast(int) y - entry.y;
        }

        entry.x = x;
        entry.y = y;
        entry.positioned = true;

        return;
    }

    if !pointer_records.allocator.proc pointer_records.allocator = context.default_allocator;

    Basic.array_add(*pointer_records, Pointer_Record.{ window, x, y, true });
}

reset_pointer :: (window: HWND) {
    for *entry: pointer_records if entry.window == window entry.positioned = false;
}

forget_pointer :: (window: HWND) {
    for entry, index: pointer_records if entry.window == window {
        Basic.array_unordered_remove_by_index(*pointer_records, index);
        return;
    }
}

windows_mouse_modifiers :: (packed: WPARAM) -> Event.Modifier_Flags {
    flags := windows_modifiers();
    flags.shift_pressed = (packed & 4) != 0;
    flags.ctrl_pressed = (packed & 8) != 0;
    sync_mouse_key(.SHIFT, flags.shift_pressed);
    sync_mouse_key(.CTRL, flags.ctrl_pressed);
    sync_mouse_key(.MOUSE_BUTTON_LEFT, (packed & 1) != 0);
    sync_mouse_key(.MOUSE_BUTTON_RIGHT, (packed & 2) != 0);
    sync_mouse_key(.MOUSE_BUTTON_MIDDLE, (packed & 16) != 0);
    sync_mouse_key(.MOUSE_BUTTON_EXTRA_1, (packed & 32) != 0);
    sync_mouse_key(.MOUSE_BUTTON_EXTRA_2, (packed & 64) != 0);

    return flags;
}

sync_mouse_key :: (key: Key_Code, down: bool) {
    state := *input_button_states[cast(int) key];
    if down state.* |= .DOWN;
    else state.* &= ~Key_Current_State.DOWN;
}

windows_modifiers :: () -> Event.Modifier_Flags {
    flags: Event.Modifier_Flags;
    flags.shift_pressed = GetKeyState(cast(s32) VK_SHIFT) < 0;
    flags.ctrl_pressed = GetKeyState(cast(s32) VK_CONTROL) < 0;
    flags.alt_pressed = GetKeyState(cast(s32) VK_MENU) < 0;
    flags.cmd_meta_pressed = GetKeyState(cast(s32) VK_LWIN) < 0 || GetKeyState(cast(s32) VK_RWIN) < 0;

    return flags;
}

left_button :: (window: HWND, down: bool) {
    emit_windows_button(window, .MOUSE_BUTTON_LEFT, down, false);
}

emit_windows_button :: (window: HWND, key: Key_Code, down: bool, repeat: bool, flags: Event.Modifier_Flags = windows_modifiers()) {
    event: Event;
    event.type = .KEYBOARD;
    event.window = window;
    event.key_code = key;
    event.key_pressed = cast(u32) down;
    event.repeat = repeat;
    event.modifier_flags = flags;
    state := *input_button_states[cast(int) key];

    if down {
        state.* |= .DOWN;
        if !repeat state.* |= .START;
    } else {
        state.* = (state.* & ~Key_Current_State.DOWN) | .END;
    }

    add_to_frame(*events_this_frame, event);
}

emit_windows_text :: (window: HWND, codepoint: u32) {
    event: Event;
    event.type = .TEXT_INPUT;
    event.window = window;
    event.utf32 = codepoint;
    event.modifier_flags = windows_modifiers();
    add_to_frame(*events_this_frame, event);
}

#scope_file

// One notch of a standard Windows mouse wheel.
WINDOWS_WHEEL_NOTCH :: 120;
