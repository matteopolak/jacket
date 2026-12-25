// Tells the library whether the program manages the mouse cursor itself.
// Sources: [@valignatev/hitboxer, ui.jai:733], [@qiekn/mewlife, modules/imgui_sgpu/input.jai:129], [@52gearsent-svg/focus, src/pointer_image.jai:136]
set_custom_cursor_handling :: (is_custom: bool) {
    Cursor.custom_cursor = is_custom;
}

// Collects the events of all windows into `events_this_frame` and the button states. Call once per frame.
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:558], [@irvingwash/pcompa, main.jai:210], [@arjenwitteveen/jai-midi, examples/keys.jai:86]
update_window_events :: () {
    input_per_frame_event_and_flag_update();
    display := Connection.get_display();
    if !display return;

    while XPending(display) > 0 {
        native: XEvent;

        XNextEvent(display, *native);
        if Hooks.filter && Hooks.filter(display, *native) continue;

        // Xlib keeps its own copy of the keyboard layout, which has to follow the server's.
        if native.type == MappingNotify {
            XRefreshKeyboardMapping(*native.xmapping);
            continue;
        }

        window := native.xany.window;
        if !Link.window_is_ours(display, window) continue;

        if native.type == KeyPress || native.type == KeyRelease {
            // A dead key, or a key of a compose sequence, is taken by the input method: it types nothing itself.
            composing := native.type == KeyPress && x11_compose(display, window, *native);

            x11_handle_key(display, window, *native, !composing);
        } else if native.type == ButtonPress || native.type == ButtonRelease {
            x11_handle_mouse_button(window, *native);
        } else if native.type == MotionNotify {
            x11_handle_motion(display, window, *native);
        } else if native.type == ConfigureNotify {
            add_resize_record(window, native.xconfigure.width, native.xconfigure.height);

            // The event counts from the parent, which is a window manager's frame more often than the screen.
            x, y: s32;
            child: Window;

            if XTranslateCoordinates(display, window, XDefaultRootWindow(display), 0, 0, *x, *y, *child) != 0 {
                add_to_frame(*move_records, Window_Move_Record.{ window, x, y });
            }
        } else if native.type == FocusIn || native.type == FocusOut {
            x11_handle_focus(window, native.type == FocusIn);
        } else if native.type == ClientMessage {
            x11_handle_client_message(display, window, *native);
        } else if native.type == DestroyNotify Connection.release_window(window);
    }

    release_keys_of_closed_windows(display);
}

#scope_module
#import "X11";
Unicode :: #import "Unicode";
Link :: #import "internal/window/x11-link";
Hooks :: #import "internal/input/x11-hooks";
Cursor :: #import "internal/input/cursor-mode";
Connection :: #import "internal/window/connection";

x11_handle_key :: (display: *Display, window: Window, native: *XEvent, types: bool) {
    // An auto-repeat arrives as a release immediately followed by an identical press; drop the pair.
    if native.type == KeyRelease && XPending(display) > 0 {
        next: XEvent;
        XPeekEvent(display, *next);
        if next.type == KeyPress && next.xkey.time == native.xkey.time && next.xkey.keycode == native.xkey.keycode return;
    }

    bytes: [64] u8;
    symbol: KeySym;
    count := XLookupString(*native.xkey, bytes.data, 64, *symbol, null);

    flags := x11_modifiers(native.xkey.state);

    // A key keeps the code it went down with: the modifiers, the layout or Num Lock may change while it is held.
    keycode := native.xkey.keycode & 0xff;
    code := pressed_codes[keycode];
    repeat := false;

    if native.type == KeyPress {
        repeat = code != .UNKNOWN && (input_button_states[cast(int) code] & .DOWN) != .NONE;
        if !repeat code = x11_key_code(display, *native.xkey, symbol);
        pressed_codes[keycode] = code;
        repeat = (input_button_states[cast(int) code] & .DOWN) != .NONE;
    } else {
        if code == .UNKNOWN code = x11_key_code(display, *native.xkey, symbol);
        pressed_codes[keycode] = .UNKNOWN;
    }

    if code != .UNKNOWN x11_button(window, code, native.type == KeyPress, repeat, flags);

    if native.type == KeyPress && types x11_text_input(display, window, *native.xkey, .{ count, bytes.data }, flags);
}

// The code of a key is that of its unshifted symbol in the layout in use, so Shift does not change it.
x11_key_code :: (display: *Display, key: *XKeyEvent, typed: KeySym) -> Key_Code {
    // What a keypad key stands for depends on Num Lock, which only the symbol Xlib looked up reflects.
    if typed >= XK_KP_Space && typed <= XK_KP_9 return get_key_code(typed);

    group := cast(s32) ((key.state >> 13) & 3);
    keycode := cast(u8) key.keycode;
    base := XkbKeycodeToKeysym(display, keycode, group, 0);
    shifted := XkbKeycodeToKeysym(display, keycode, group, 1);

    // Some layouts, such as French, have the digits of the number row on Shift.
    if shifted >= #char "0" && shifted <= #char "9" && !(base >= #char "a" && base <= #char "z") return cast(Key_Code) shifted;

    code := get_key_code(base);
    if code != .UNKNOWN || !is_other_script(base) return code;

    // A key that types another script, such as Cyrillic or Greek, is named by another layout of the keyboard, or else
    // by what a US keyboard has in its place.
    for other: 0..3 {
        code = get_key_code(XkbKeycodeToKeysym(display, keycode, cast(s32) other, 0));
        if code != .UNKNOWN return code;
    }

    return us_key_code(key.keycode);
}

// Whether a key symbol is a letter of a script other than Latin: the older symbol sets from Katakana to Hangul, or a
// Unicode symbol from the Greek block up.
is_other_script :: (symbol: KeySym) -> bool {
    if symbol >= 0x4a1 && symbol <= 0xeff return true;
    if symbol >= 0x1001e00 && symbol <= 0x1001eff return false;
    return symbol >= 0x1000370 && symbol <= 0x110ffff;
}

// The code at this place on a US keyboard, by the key codes of the Linux input layer.
us_key_code :: (keycode: u32) -> Key_Code {
    for row: US_ROWS {
        if keycode >= row.first && keycode < row.first + cast(u32) row.keys.count return cast(Key_Code) row.keys[keycode - row.first];
    }

    return .UNKNOWN;
}

x11_text_input :: (display: *Display, window: Window, key: *XKeyEvent, latin1: string, flags: Event.Modifier_Flags) {
    ic := text_context(display);

    if !ic {
        // Without an input context Xlib only gives Latin-1.
        for latin1 x11_text_character(window, it, flags);
        return;
    }

    small: [128] u8;
    bytes: [] u8 = small;
    status: s32;
    symbol: KeySym;
    count := Xutf8LookupString(ic, key, bytes.data, cast(s32) bytes.count, *symbol, *status);

    // A sequence may commit more than that: the count is then what it needs.
    if status == XBufferOverflow {
        bytes = Basic.NewArray(count, u8, allocator = Basic.temp);
        count = Xutf8LookupString(ic, key, bytes.data, cast(s32) bytes.count, *symbol, *status);
    }

    if status != XLookupChars && status != XLookupBoth return;

    offset := 0;

    while offset < count {
        character, length, converted := Unicode.character_utf8_to_utf32(bytes.data + offset, count - offset, true);
        if converted != .CONVERSION_OK break;

        x11_text_character(window, character, flags);
        offset += length;
    }
}

x11_text_character :: (window: Window, character: u32, flags: Event.Modifier_Flags) {
    if character <= 31 || character == 127 return;

    event: Event;
    event.type = .TEXT_INPUT;
    event.window = window;
    event.utf32 = character;
    event.modifier_flags = flags;
    add_to_frame(*events_this_frame, event);
}

// Offers a key press to Xlib's input method, which holds back the keys of a sequence and then sends one press of no
// key that types the result. Returns whether it took this one.
x11_compose :: (display: *Display, window: Window, native: *XEvent) -> bool {
    ic := text_context(display);
    if !ic return false;

    // Xlib filters the events of the window a context was made for, so another window needs another context.
    if window != composing_window {
        composing_window = window;
        XDestroyIC(ic);
        input_context = XCreateIC(input_method, XNInputStyle.data, cast(u64) (XIMPreeditNothing | XIMStatusNothing), XNClientWindow.data, window, XNFocusWindow.data, window, cast(*void) null);
        ic = input_context;
    }

    return XFilterEvent(native, None) != 0;
}

// The context that turns key presses into text in any script. It uses the input method built into Xlib, not one the
// user's session may run: that one needs every event offered to it first, which `Extensions/Desktop` does for programs
// that compose text. Null when Xlib cannot open it.
text_context :: (display: *Display) -> XIC {
    if text_context_tried return input_context;

    text_context_tried = true;

    // The modifiers are the program's, so they are put back. Xlib returns null before any were set.
    current := XSetLocaleModifiers(null);
    length: s64;

    while current && current[length] length += 1;

    previous := Basic.to_c_string(string.{ length, current });

    defer Basic.free(previous);
    XSetLocaleModifiers("@im=none");

    method := XOpenIM(display, null, null, null);

    XSetLocaleModifiers(previous);

    input_method = method;
    if method input_context = XCreateIC(method, XNInputStyle.data, cast(u64) (XIMPreeditNothing | XIMStatusNothing), cast(*void) null);

    return input_context;
}

x11_handle_mouse_button :: (window: Window, native: *XEvent) {
    Basic.assert(native.type == ButtonPress || native.type == ButtonRelease);

    button := native.xbutton.button;
    flags := x11_modifiers(native.xbutton.state);

    if button >= 4 && button <= 7 {
        if native.type == ButtonPress x11_wheel(window, button, flags);
        return;
    }

    code := Key_Code.UNKNOWN;
    if button == 1 code = .MOUSE_BUTTON_LEFT;
    if button == 2 code = .MOUSE_BUTTON_MIDDLE;
    if button == 3 code = .MOUSE_BUTTON_RIGHT;
    if button == X11_BUTTON_EXTRA_1 code = .MOUSE_BUTTON_EXTRA_1;
    if button == X11_BUTTON_EXTRA_2 code = .MOUSE_BUTTON_EXTRA_2;
    if code != .UNKNOWN x11_button(window, code, native.type == ButtonPress, false, flags);
}

x11_wheel :: (window: Window, button: u32, flags: Event.Modifier_Flags) {
    event: Event;
    event.type = .MOUSE_WHEEL;
    event.window = window;
    event.modifier_flags = flags;
    event.typical_wheel_delta = WHEEL_DELTA;
    event.wheel_delta = WHEEL_DELTA;
    if button == X11_WHEEL_DOWN || button == X11_WHEEL_LEFT event.wheel_delta = -WHEEL_DELTA;

    if button <= X11_WHEEL_DOWN {
        mouse_delta_z += event.wheel_delta;
        mouse_wheel_delta.vertical += event.wheel_delta;
        event.key_code = .MOUSE_WHEEL_UP;
        if button == X11_WHEEL_DOWN event.key_code = .MOUSE_WHEEL_DOWN;
    } else {
        mouse_wheel_delta.horizontal += event.wheel_delta;
    }

    add_to_frame(*events_this_frame, event);
}

x11_handle_motion :: (display: *Display, window: Window, native: *XEvent) {
    Basic.assert(native.type == MotionNotify);

    if !Cursor.custom_cursor && !Cursor.is_kept(window) XUndefineCursor(display, window);

    dx, dy := Connection.pointer_motion(window, native.xmotion.x, native.xmotion.y);

    mouse_delta_x += dx;
    mouse_delta_y += dy;
}

x11_handle_focus :: (window: Window, gained: bool) {
    input_application_has_focus = gained;
    event: Event;
    event.type = .WINDOW;
    event.window = window;
    event.window_event_type = .LOST_FOCUS;
    if gained event.window_event_type = .GAINED_FOCUS;

    add_to_frame(*events_this_frame, event);

    if !gained for state, index: input_button_states {
        if (state & .DOWN) != .NONE && follows_focus(cast(Key_Code) index) x11_button(window, cast(Key_Code) index, false, false, .{});
    }
}

x11_handle_client_message :: (display: *Display, window: Window, native: *XEvent) {
    Basic.assert(native.type == ClientMessage);

    protocols := XInternAtom(display, "WM_PROTOCOLS", 0);
    close_atom := XInternAtom(display, "WM_DELETE_WINDOW", 0);

    if native.xclient.message_type == protocols && native.xclient.format == 32 && cast(Atom) native.xclient.data.l[0] == close_atom {
        event: Event;
        event.type = .QUIT;
        event.window = window;
        add_to_frame(*events_this_frame, event);
    }
}

x11_modifiers :: (state: u32) -> Event.Modifier_Flags {
    flags: Event.Modifier_Flags;
    flags.shift_pressed = (state & ShiftMask) != 0;
    flags.ctrl_pressed = (state & ControlMask) != 0;
    flags.alt_pressed = (state & Mod1Mask) != 0;
    flags.cmd_meta_pressed = (state & Mod4Mask) != 0;

    return flags;
}

x11_button :: (window: Window, code: Key_Code, down: bool, repeat: bool, flags: Event.Modifier_Flags) {
    state := *input_button_states[cast(int) code];

    if down {
        held_in[cast(int) code] = window;
        state.* |= .DOWN;
        if !repeat state.* |= .START;
    } else state.* = (state.* & ~Key_Current_State.DOWN) | .END;

    event: Event;
    event.type = .KEYBOARD;
    event.window = window;
    event.key_code = code;
    event.key_pressed = cast(u32) down;
    event.repeat = repeat;
    event.modifier_flags = flags;
    add_to_frame(*events_this_frame, event);
}

#scope_file

// A closed window gets no more events, so nothing would release what was held in it.
release_keys_of_closed_windows :: (display: *Display) {
    for state, index: input_button_states {
        window := held_in[index];

        if (state & .DOWN) != .NONE && window && !Link.window_is_ours(display, window) {
            x11_button(window, cast(Key_Code) index, false, false, .{});
        }
    }
}

// The window each key or button was last pressed in.
held_in: [NUM_BUTTON_STATES] Window;

// The code each X key code went down as, until it is released.
pressed_codes: [256] Key_Code;

input_context: XIC;
input_method: XIM;
composing_window: Window;
text_context_tried: bool;

US_Row :: struct {
    first: u32;
    keys: string;
}

US_ROWS :: US_Row.[
    .{ 10, "1234567890-=" },
    .{ 24, "QWERTYUIOP[]" },
    .{ 38, "ASDFGHJKL;'`" },
    .{ 51, "\\ZXCVBNM,./" },
];

// Core X11 pointer button numbers past the three standard buttons.
X11_WHEEL_DOWN :: 5;
X11_WHEEL_LEFT :: 6;
X11_BUTTON_EXTRA_1 :: 8;
X11_BUTTON_EXTRA_2 :: 9;
