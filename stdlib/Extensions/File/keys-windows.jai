// The console's key events, with line input and echo switched off.

#scope_module

sys_start_key_input :: () -> Fs_Failure {
    console := Kernel.GetStdHandle(.STD_INPUT_HANDLE);

    if Kernel.GetConsoleMode(console, *saved_mode) == 0 return .{ .UNSUPPORTED, 0, "" };

    key_console = console;

    // The program can end by Ctrl+C or a closed window, by returning from `main`, by `exit` or by a crash. `exit`
    // ends the process without the C runtime's handlers, and `Debug`'s crash handler does not call the filter
    // before it, so both are told separately.
    if !end_watched {
        end_watched = true;
        Kernel.SetConsoleCtrlHandler(restore_on_control, 1);
        earlier_filter = Kernel.SetUnhandledExceptionFilter(restore_on_crash);
        C_Runtime._crt_atexit(restore_at_exit);
    }

    mode_changed = true;
    End_Restore.on_end = restore_at_exit;
    repeats = 0;
    high_half = 0;

    // `ENABLE_PROCESSED_INPUT` stays, so Ctrl+C interrupts.
    if Kernel.SetConsoleMode(console, raw_mode()) == 0 {
        failure := system_failure("");
        sys_stop_key_input();

        return failure;
    }

    return .{};
}

sys_stop_key_input :: () {
    restore();
    mode_changed = false;
}

sys_read_key :: (timeout_ms: s64) -> Key_Press, bool {
    if repeats > 0 {
        repeats -= 1;

        return repeated, true;
    }

    // A program that runs another may have had the mode changed.
    Kernel.SetConsoleMode(key_console, raw_mode());

    deadline := cast(s64) Kernel.GetTickCount64() + timeout_ms;

    while true {
        wait: u32 = 0xFFFF_FFFF;

        if timeout_ms >= 0 wait = cast(u32) clamp(deadline - cast(s64) Kernel.GetTickCount64(), 0, 0x7fff_ffff);

        if Kernel.WaitForSingleObject(key_console, wait) != 0 return .{}, false;

        record: Kernel.INPUT_RECORD;
        count: u32;

        if Kernel.ReadConsoleInputW(key_console, *record, 1, *count) == 0 || count == 0 return .{}, false;

        press, known, count_again := decode(record);

        if known {
            repeated = press;
            repeats = count_again;

            return press, true;
        }
    }

    return .{}, false;
}

#scope_file

Kernel :: #import "internal/bindings/windows-api/kernel";
C_Runtime :: #import "internal/bindings/c-runtime-windows";
End_Restore :: #import "internal/end-restore";

RIGHT_ALT :: 0x01;
LEFT_ALT :: 0x02;
RIGHT_CTRL :: 0x04;
LEFT_CTRL :: 0x08;
SHIFT :: 0x10;

key_console: Kernel.HANDLE;
saved_mode: u32;
mode_changed: bool;
end_watched: bool;
earlier_filter: Kernel.LPTOP_LEVEL_EXCEPTION_FILTER;

repeated: Key_Press;
repeats: s64;
high_half: u16;

raw_mode :: () -> u32 {
    return saved_mode & ~cast(u32) (Kernel.ENABLE_LINE_INPUT | Kernel.ENABLE_ECHO_INPUT);
}

restore :: () #no_context {
    if mode_changed Kernel.SetConsoleMode(key_console, saved_mode);
}

restore_on_control :: (ctrl_type: u32) -> Kernel.WINBOOL #c_call {
    restore();

    // The next handler, or the default that ends the program, still runs.
    return 0;
}

restore_on_crash :: (exception: *Kernel._EXCEPTION_POINTERS) -> s32 #c_call {
    restore();

    if earlier_filter return earlier_filter(exception);

    return 0;
}

restore_at_exit :: () #c_call {
    restore();
}

// The key press `record` tells of, whether it tells of one, and how many times more the key repeated.
decode :: (record: Kernel.INPUT_RECORD) -> Key_Press, bool, s64 {
    if record.EventType != Kernel.KEY_EVENT return .{}, false, 0;

    event := record.Event.KeyEvent;
    virtual := event.wVirtualKeyCode;

    // Of the keys let go, only Alt can carry a character: one composed on the number pad.
    if !event.bKeyDown && virtual != 0x12 return .{}, false, 0;

    unit := event.uChar.UnicodeChar;

    if !event.bKeyDown && !unit return .{}, false, 0;

    state := event.dwControlKeyState;
    press: Key_Press;

    press.ctrl = (state & (LEFT_CTRL | RIGHT_CTRL)) != 0;
    press.alt = (state & (LEFT_ALT | RIGHT_ALT)) != 0;
    press.shift = (state & SHIFT) != 0;

    if virtual == {
        case 0x08; press.key = .BACKSPACE;
        case 0x09; press.key = .TAB;
        case 0x0D; press.key = .ENTER;
        case 0x1B; press.key = .ESCAPE;
        case 0x21; press.key = .PAGE_UP;
        case 0x22; press.key = .PAGE_DOWN;
        case 0x23; press.key = .END;
        case 0x24; press.key = .HOME;
        case 0x25; press.key = .LEFT;
        case 0x26; press.key = .UP;
        case 0x27; press.key = .RIGHT;
        case 0x28; press.key = .DOWN;
        case 0x2D; press.key = .INSERT;
        case 0x2E; press.key = .DELETE;
        case;
            code := cast(u32) unit;

            // With Ctrl the console gives a control code, or nothing: the key's own letter or digit says more.
            if code < 32 {
                if !press.ctrl return .{}, false, 0;

                if virtual >= #char "A" && virtual <= #char "Z" code = virtual + 32;
                else if virtual >= #char "0" && virtual <= #char "9" || virtual == 0x20 code = virtual;
                else if code code += 0x40;
                else return .{}, false, 0;
            }

            if code >= 0xD800 && code <= 0xDBFF {
                high_half = unit;

                return .{}, false, 0;
            }

            if code >= 0xDC00 && code <= 0xDFFF {
                code = 0x10000 + ((cast(u32) high_half - 0xD800) << 10) + (code - 0xDC00);
                high_half = 0;
            }

            // AltGr is reported as Ctrl with the right Alt; what it types is an ordinary character.
            if unit >= 32 && (state & RIGHT_ALT) && (state & LEFT_CTRL) {
                press.ctrl = false;
                press.alt = false;
            }

            press.key = .CHARACTER;
            press.code = code;
            press.shift = false;
    }

    return press, true, max(cast(s64) event.wRepeatCount - 1, 0);
}
