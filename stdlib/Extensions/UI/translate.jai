// Turns an `Input` event into the UI's own calls. Every system uses it; the window systems that produce the events differ.

#scope_module

translate_event :: (ui: *UI_State, event: Event) {
    mods: Modifiers;
    mods.shift = event.shift_pressed;
    mods.ctrl = event.ctrl_pressed;
    mods.alt = event.alt_pressed;
    mods.super = event.cmd_meta_pressed;

    if event.type == {
        case .QUIT;
            ui.quit = true;
        case .KEYBOARD;
            if event.key_code == .MOUSE_BUTTON_LEFT || event.key_code == .MOUSE_BUTTON_RIGHT || event.key_code == .MOUSE_BUTTON_MIDDLE {
                button := Mouse_Button.LEFT;
                if event.key_code == .MOUSE_BUTTON_RIGHT button = .RIGHT;
                if event.key_code == .MOUSE_BUTTON_MIDDLE button = .MIDDLE;

                if event.key_pressed send_mouse_down(ui, button, mods);
                else send_mouse_up(ui, button, mods);
            } else if event.key_pressed {
                send_key(ui, event.key_code, mods, event.repeat);
            } else {
                send_key_up(ui, event.key_code, mods);
            }
        case .TEXT_INPUT;
            // Shortcuts (Cmd+C, Ctrl+V) arrive as text too; they are keys, not typing.
            if primary_held(mods) && !mods.alt return;

            array_add(*ui.input.events, .{ kind = .TEXT, character = event.utf32, mods = mods });
        case .WINDOW;
            if event.window_event_type == .LOST_FOCUS set_window_focus(ui, false);

            if event.window_event_type == .GAINED_FOCUS {
                set_window_focus(ui, true);
                refresh_cursor(ui);
            }
        case .MOUSE_WHEEL;
            // A trackpad's points move the content by as many points on screen; a notched wheel moves it by lines.
            amount := -cast(float) event.wheel_delta;

            if event.wheel_precise {
                amount /= ui.zoom;

                if event.key_code == .UNKNOWN send_scroll(ui, amount, 0);
                else send_scroll(ui, 0, amount);
            } else {
                scale := cast(float) abs(event.typical_wheel_delta);
                if scale == 0 scale = 1;

                amount /= scale;

                if event.key_code == .UNKNOWN send_wheel(ui, amount, 0);
                else send_wheel(ui, 0, amount);
            }
        case; // Other members deliberately do nothing.
    }
}

// The window gained or lost the system's keyboard focus. The widget with the focus keeps it, so typing goes on there
// when the window comes back; while it is away that widget is told its focus is lost, which ends a composition or a
// held key, and draws no caret.
set_window_focus :: (ui: *UI_State, focused: bool) {
    if ui.window_blurred != focused return;

    ui.window_blurred = !focused;

    node := ui.focus;

    if !node return;

    push_ui(ui);
    defer pop_ui();

    invalidate_paint(node);

    if !focused {
        ui.ime_active = false;

        if node.on_input.proc node.on_input.proc(node.on_input.data, ui, node, .{ kind = .FOCUS_LOST });
    }
}
