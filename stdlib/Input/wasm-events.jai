// The browser: input comes from the page's canvas. The page turns DOM events into canvas events
// and hands them to the host (crates/jai-wasm/js/canvas_input.mjs does it for a canvas), and
// `update_window_events` reads them through the host's `jai_canvas_poll_event`. Without such a
// host (a program run outside a page) there is simply no input.
//
// A canvas event is 32 bytes, eight 32-bit fields: kind, key, pressed, modifiers, x, y, utf32,
// repeat. The kinds are the `CANVAS_` constants below; `key` is a `Key_Code`, so the page maps DOM
// keys to it; modifiers are bits: 1 shift, 2 ctrl, 4 alt, 8 meta.

// Collects the canvas's events into `events_this_frame` and the button states. Call once per frame.
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:558], [@irvingwash/pcompa, main.jai:210], [@arjenwitteveen/jai-midi, examples/keys.jai:86]
update_window_events :: () {
    input_per_frame_event_and_flag_update();
    if !canvas_input_available() return;

    native: Canvas_Event;
    while jai_canvas_poll_event(*native) != 0 handle_canvas_event(native);
}

#scope_module

// Canvas event kinds.
CANVAS_KEY :: 1; // a key or mouse button (`key` is MOUSE_BUTTON_* for buttons) went down or up
CANVAS_TEXT :: 2; // a character was typed: `utf32`
CANVAS_FOCUS :: 3; // the canvas gained (`pressed` 1) or lost (0) the keyboard focus
CANVAS_WHEEL :: 4; // the wheel turned: `y` in `WHEEL_DELTA` units, positive away from the user
CANVAS_QUIT :: 5; // the page is going away
CANVAS_POINTER :: 6; // the pointer moved to `x`, `y` (canvas pixels from the top left)
CANVAS_RESIZE :: 7; // the canvas now has `x` by `y` pixels

// One event as the host writes it.
Canvas_Event :: struct {
    kind: u32;
    key: u32;
    pressed: u32;
    modifiers: u32;
    x: s32;
    y: s32;
    utf32: u32;
    repeat: u32;
}

#assert size_of(Canvas_Event) == 32;

canvas_pointer_x: int;
canvas_pointer_y: int;
canvas_pointer_known: bool;

// Asked once: whether the page's host can hand out canvas events.
canvas_input_available :: () -> bool {
    if canvas_probe == 0 {
        name := "jai_canvas_poll_event";
        canvas_probe = ifx jai_host_provides(name.data, cast(u64) name.count) then 1 else 2;
    }

    return canvas_probe == 1;
}

canvas_probe: u8;

handle_canvas_event :: (native: Canvas_Event) {
    flags: Event.Modifier_Flags;
    flags.shift_pressed = (native.modifiers & 1) != 0;
    flags.ctrl_pressed = (native.modifiers & 2) != 0;
    flags.alt_pressed = (native.modifiers & 4) != 0;
    flags.cmd_meta_pressed = (native.modifiers & 8) != 0;

    if native.kind == {
        case CANVAS_KEY;
            if native.key == 0 || native.key >= NUM_BUTTON_STATES return;

            canvas_button(cast(Key_Code) native.key, native.pressed != 0, native.repeat != 0, flags);

        case CANVAS_TEXT;
            if native.utf32 <= 31 || native.utf32 == 127 return;

            event: Event;
            event.type = .TEXT_INPUT;
            event.utf32 = native.utf32;
            event.modifier_flags = flags;
            add_to_frame(*events_this_frame, event);

        case CANVAS_FOCUS;
            gained := native.pressed != 0;

            input_application_has_focus = gained;

            event: Event;
            event.type = .WINDOW;
            event.window_event_type = ifx gained then Window_Event_Type.GAINED_FOCUS else .LOST_FOCUS;
            add_to_frame(*events_this_frame, event);

            // Keys held when the focus goes would otherwise stay down for good.
            if !gained for state, index: input_button_states {
                if (state & .DOWN) != .NONE && follows_focus(cast(Key_Code) index) canvas_button(cast(Key_Code) index, false, false, .{});
            }

        case CANVAS_WHEEL;
            mouse_wheel_delta.vertical += native.y;
            mouse_wheel_delta.horizontal += native.x;
            mouse_delta_z += native.y;

            // One event for each axis that turned. A horizontal one names no direction, as elsewhere.
            for amount, axis: int.[native.y, native.x] {
                if !amount continue;

                event: Event;
                event.type = .MOUSE_WHEEL;
                event.modifier_flags = flags;
                event.typical_wheel_delta = WHEEL_DELTA;
                event.wheel_delta = cast(type_of(event.wheel_delta)) amount;
                if axis == 0 event.key_code = ifx amount > 0 then Key_Code.MOUSE_WHEEL_UP else .MOUSE_WHEEL_DOWN;

                add_to_frame(*events_this_frame, event);
            }

        case CANVAS_QUIT;
            event: Event;
            event.type = .QUIT;
            add_to_frame(*events_this_frame, event);

        case CANVAS_POINTER;
            if canvas_pointer_known {
                mouse_delta_x += native.x - canvas_pointer_x;
                mouse_delta_y += native.y - canvas_pointer_y;
            }

            canvas_pointer_x = native.x;
            canvas_pointer_y = native.y;
            canvas_pointer_known = true;

        case CANVAS_RESIZE;
            // The one canvas has no handle: every window value names it.
            add_resize_record(WT.INVALID_WINDOW, native.x, native.y);

        case; // A kind from a newer page: ignored.
    }
}

canvas_button :: (code: Key_Code, down: bool, repeat: bool, flags: Event.Modifier_Flags) {
    state := *input_button_states[cast(int) code];

    if down {
        state.* |= .DOWN;
        if !repeat state.* |= .START;
    } else state.* = (state.* & ~Key_Current_State.DOWN) | .END;

    event: Event;
    event.type = .KEYBOARD;
    event.key_code = code;
    event.key_pressed = cast(u32) down;
    event.repeat = repeat;
    event.modifier_flags = flags;
    add_to_frame(*events_this_frame, event);
}

Wasm_Host :: #import "internal/bindings/wasm-host";

jai_host_provides :: Wasm_Host.jai_host_provides;
jai_canvas_poll_event :: Wasm_Host.jai_canvas_poll_event;
