// `termios` without line buffering or echo, and the escape sequences terminals send for the keys that type nothing.
//
// A handler per signal gives the terminal its mode back before the process ends. It does not stay in front of what
// the program installed: it puts the earlier action back and runs it.

#scope_module

sys_start_key_input :: () -> Fs_Failure {
    if P.isatty(0) != 1 return .{ .UNSUPPORTED, 0, "" };
    if Terminal.tcgetattr(0, *saved_mode) != 0 return system_failure("");

    raw_mode = saved_mode;
    // Ctrl+S, Ctrl+Q and Enter's carriage return arrive as they are. `ISIG` stays, so Ctrl+C interrupts.
    raw_mode.c_iflag &= ~cast(Terminal.tcflag_t) (Terminal.IXON | Terminal.ICRNL);
    raw_mode.c_lflag &= ~cast(Terminal.tcflag_t) (Terminal.ICANON | Terminal.ECHO | Terminal.IEXTEN);
    raw_mode.c_cc[Terminal.VMIN] = 1;
    raw_mode.c_cc[Terminal.VTIME] = 0;

    // The handlers come first: from the moment the mode changes, a signal must be able to put it back.
    for SIGNALS watch_signal(it);

    if !exit_watched {
        exit_watched = true;
        Stdlib.atexit(restore_at_exit);
    }

    mode_changed = true;
    // `Debug`'s crash handler exits without calling the handler before it.
    Crash_Restore.on_crash = restore_at_exit;

    if Terminal.tcsetattr(0, Terminal.TCSANOW, *raw_mode) != 0 {
        failure := system_failure("");
        sys_stop_key_input();

        return failure;
    }

    return .{};
}

sys_stop_key_input :: () {
    if mode_changed Terminal.tcsetattr(0, Terminal.TCSANOW, *saved_mode);

    mode_changed = false;

    for SIGNALS {
        current: Signals.sigaction_t;

        // An action the program installed since stays.
        if Signals.sigaction(it, null, *current) == 0 && current.sa_sigaction == on_signal {
            Signals.sigaction(it, *earlier[it], null);
        }
    }
}

sys_read_key :: (timeout_ms: s64) -> Key_Press, bool {
    while true {
        first, got := next_byte(timeout_ms);

        if !got return .{}, false;

        press, known := decode(first);

        if known return press, true;
    }

    return .{}, false;
}

#scope_file

P :: #import "internal/bindings/posix/files";
Terminal :: #import "internal/bindings/posix/terminal";
Signals :: #import "internal/bindings/posix/signals";
Stdlib :: #import "internal/bindings/posix/stdlib";
Poll :: #import "internal/bindings/posix/poll";
Errno :: #import "internal/bindings/posix/errno";
Crash_Restore :: #import "internal/crash-restore";

// How long the rest of an escape sequence may take to follow its ESC. A person cannot type that fast.
SEQUENCE_WAIT_MS :: 50;

SIGNALS :: s32.[
    Signals.SIGHUP, Signals.SIGINT, Signals.SIGQUIT, Signals.SIGILL, Signals.SIGTRAP, Signals.SIGABRT,
    Signals.SIGBUS, Signals.SIGFPE, Signals.SIGSEGV, Signals.SIGTERM, Signals.SIGCONT,
];

saved_mode: Terminal.termios;
raw_mode: Terminal.termios;
// Whether the terminal is in the raw mode now. The handlers read it.
mode_changed: bool;
exit_watched: bool;
resumed: bool;

// What each signal did before `on_signal`, by signal number, and whether `on_signal` is running for it (two
// handlers that each call the one before would otherwise call each other).
earlier: [32] Signals.sigaction_t;
running: [32] bool;

watch_signal :: (signal: s32) {
    current: Signals.sigaction_t;

    if Signals.sigaction(signal, null, *current) != 0 return;
    if current.sa_sigaction == on_signal return;
    // An ignored signal ends nothing.
    if signal != Signals.SIGCONT && cast(u64) cast(*void) current.sa_handler == 1 return;

    earlier[signal] = current;

    action: Signals.sigaction_t;
    action.sa_sigaction = on_signal;
    action.sa_flags = xx (Signals.SA_SIGINFO | Signals.SA_ONSTACK);
    Signals.sigemptyset(*action.sa_mask);
    Signals.sigaction(signal, *action, null);
}

on_signal :: (signal: s32, info: *Signals.siginfo_t, secret: *void) #c_call {
    if running[signal] return;

    running[signal] = true;

    previous := *earlier[signal];
    handler := cast(u64) cast(*void) previous.sa_handler;

    if signal == Signals.SIGCONT {
        // The shell that stopped the program left the terminal in its own mode.
        if mode_changed Terminal.tcsetattr(0, Terminal.TCSANOW, *raw_mode);

        resumed = true;
    } else {
        fault := signal == Signals.SIGILL || signal == Signals.SIGTRAP || signal == Signals.SIGABRT
            || signal == Signals.SIGBUS || signal == Signals.SIGFPE || signal == Signals.SIGSEGV;

        // A handler for anything else decides for itself whether the program goes on, as `Io.catch_interrupts` does.
        if (fault || handler == 0) && mode_changed Terminal.tcsetattr(0, Terminal.TCSANOW, *saved_mode);

        // A fault returns to the instruction that raised it, and `raise` is pending until this handler returns.
        if fault || handler == 0 Signals.sigaction(signal, previous, null);

        if handler == 0 Signals.raise(signal);
    }

    if handler > 1 {
        if previous.sa_flags & Signals.SA_SIGINFO previous.sa_sigaction(signal, xx info, secret);
        else previous.sa_handler(signal);
    }

    running[signal] = false;
}

restore_at_exit :: () #c_call {
    if mode_changed Terminal.tcsetattr(0, Terminal.TCSANOW, *saved_mode);
}

// The next byte of standard input, waiting at most `timeout_ms` (-1: without a limit).
next_byte :: (timeout_ms: s64) -> u8, bool {
    while true {
        wait: Poll.pollfd;
        wait.fd = 0;
        wait.events = Poll.POLLIN;
        resumed = false;

        ready := Poll.poll(*wait, 1, cast(s32) min(timeout_ms, 0x7fff_ffff));

        if ready == 0 return 0, false;

        if ready > 0 {
            byte: u8;
            got := cast(s64) P.read(0, *byte, 1);

            if got == 1 return byte, true;
            if got == 0 return 0, false;
        }

        // Another signal ends the wait, so a program that catches one can act on it.
        if Errno.errno() != Errno.EINTR || !resumed return 0, false;
    }

    return 0, false;
}

// The key press that starts with `first`, and whether `Key` names it.
decode :: (first: u8) -> Key_Press, bool {
    press: Key_Press;

    if first != 0x1B return plain(first), true;

    second, more := next_byte(SEQUENCE_WAIT_MS);

    if !more return .{ key = .ESCAPE }, true;

    if second != #char "[" && second != #char "O" {
        press = plain(second);
        press.alt = true;

        return press, true;
    }

    // `ESC [ number ; modifiers final`, or `ESC O final`.
    numbers: [2] s64;
    at := 0;
    final: u8;
    any := false;

    while true {
        byte, got := next_byte(SEQUENCE_WAIT_MS);

        if !got break;

        any = true;

        if byte >= #char "0" && byte <= #char "9" {
            numbers[at] = min(numbers[at] * 10 + byte - #char "0", 1000);
        } else if byte == #char ";" {
            at = 1;
        } else if byte >= 0x40 {
            final = byte;

            break;
        }
    }

    if !any return .{ key = .CHARACTER, code = second, alt = true }, true;

    if final == {
        case #char "A"; press.key = .UP;
        case #char "B"; press.key = .DOWN;
        case #char "C"; press.key = .RIGHT;
        case #char "D"; press.key = .LEFT;
        case #char "H"; press.key = .HOME;
        case #char "F"; press.key = .END;
        case #char "M"; press.key = .ENTER;
        case #char "Z";
            press.key = .TAB;
            press.shift = true;
        case #char "~";
            if numbers[0] == {
                case 1; #through;
                case 7; press.key = .HOME;
                case 2; press.key = .INSERT;
                case 3; press.key = .DELETE;
                case 4; #through;
                case 8; press.key = .END;
                case 5; press.key = .PAGE_UP;
                case 6; press.key = .PAGE_DOWN;
                case; return press, false;
            }
        case;
            return press, false;
    }

    if numbers[1] > 1 {
        held := numbers[1] - 1;

        press.shift ||= (held & 1) != 0;
        press.alt = (held & 2) != 0;
        press.ctrl = (held & 4) != 0;
    }

    return press, true;
}

// A key that is not an escape sequence: a control byte or a UTF-8 character.
plain :: (first: u8) -> Key_Press {
    if first == #char "\r" || first == #char "\n" return .{ key = .ENTER };
    if first == #char "\t" return .{ key = .TAB };
    if first == 0x7F || first == 0x08 return .{ key = .BACKSPACE };
    if first == 0x1B return .{ key = .ESCAPE };
    if first == 0 return .{ key = .CHARACTER, code = #char " ", ctrl = true };
    if first <= 26 return .{ key = .CHARACTER, code = cast(u32) (first - 1 + #char "a"), ctrl = true };
    if first < 32 return .{ key = .CHARACTER, code = cast(u32) (first + 0x40), ctrl = true };
    if first < 128 return .{ key = .CHARACTER, code = first };

    extra: s64;
    code: u32;

    if (first & 0xE0) == 0xC0 {
        extra = 1;
        code = first & 0x1F;
    } else if (first & 0xF0) == 0xE0 {
        extra = 2;
        code = first & 0x0F;
    } else if (first & 0xF8) == 0xF0 {
        extra = 3;
        code = first & 0x07;
    } else {
        return .{ key = .CHARACTER, code = 0xFFFD };
    }

    for 1..extra {
        byte, got := next_byte(SEQUENCE_WAIT_MS);

        if !got || (byte & 0xC0) != 0x80 return .{ key = .CHARACTER, code = 0xFFFD };

        code = (code << 6) | (byte & 0x3F);
    }

    return .{ key = .CHARACTER, code = code };
}
