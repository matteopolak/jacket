// One key press at a time, without waiting for Enter and without echo, from a terminal or a Windows console.

#scope_export

// Which key a `Key_Press` is. `CHARACTER` is any key that types a character; `code` says which.
Key :: enum u8 {
    CHARACTER;
    ENTER;
    ESCAPE;
    BACKSPACE;
    TAB;
    UP;
    DOWN;
    LEFT;
    RIGHT;
    HOME;
    END;
    PAGE_UP;
    PAGE_DOWN;
    INSERT;
    DELETE;
}

// A key and the modifiers held with it. `code` is the Unicode code point of a `CHARACTER`, 0 for the other keys. With
// `ctrl`, a letter arrives in lower case. A terminal does not report `shift` for characters (the case shows it), and
// some combinations arrive as others: Ctrl+I as `TAB`, Ctrl+M and Ctrl+J as `ENTER`, Ctrl+H as `BACKSPACE`.
Key_Press :: struct {
    key: Key;
    code: u32;
    ctrl: bool;
    alt: bool;
    shift: bool;
}

// The terminal set up to give key presses. Close it with `stop_key_input`.
Key_Input :: struct {
    open: bool;
}

// Switches the terminal (or Windows console) on standard input to give each key as it is pressed, without echo, until
// `stop_key_input`. Ctrl+C still interrupts the program. The terminal gets its old mode back from `stop_key_input`,
// when the program exits, and when a signal or a crash ends it, also after `Debug.init`. It fails with `UNSUPPORTED`
// when standard input is not a terminal (a pipe or a file). Only one may be open at a time. A call on wasm or Android does
// not compile.
//
// ```jai,only(linux, macos, windows, ios)
// keys, failure := start_key_input();
// if !failed(failure) {
//     defer stop_key_input(*keys);
//     print("Press a key.\n");
//     press, ok := read_key(*keys, timeout_ms = 0);
//     if ok print("%\n", press.key);
// }
// ```
start_key_input :: () -> Key_Input, Fs_Failure {
    assert(!key_input_open, "start_key_input: key input is already open; stop_key_input it first");

    failure := sys_start_key_input();

    if failed(failure) return .{}, failure;

    key_input_open = true;

    return .{ true }, .{};
}

// Waits for the next key press, at most `timeout_ms` milliseconds (-1 waits without a limit). `ok` is false when the
// time ran out, the input ended, or a signal that the program catches arrived during the wait. A signal that arrives
// just before the wait starts does not end it: with `Io.catch_interrupts`, give a timeout and check `Io.interrupted`
// between calls. It blocks the thread: in an `Io` fiber no other fiber runs meanwhile, so call it there with a short
// timeout and sleep between calls. Function keys and other keys that `Key` does not name are skipped. `stop_key_input` shows an example.
read_key :: (input: *Key_Input, timeout_ms: s64 = -1) -> Key_Press, ok: bool {
    assert(input.open, "read_key: the key input is closed");

    press, ok := sys_read_key(timeout_ms);

    return press, ok;
}

// Gives the terminal back its old mode. Stopping a closed or failed input does nothing.
//
// ```jai,only(linux, macos, windows, ios)
// keys, failure := start_key_input();
// defer stop_key_input(*keys);
//
// if !failed(failure) {
//     while true {
//         press, ok := read_key(*keys, timeout_ms = 0);
//         if !ok || press.key == .ESCAPE break;
//     }
// }
// ```
stop_key_input :: (input: *Key_Input) {
    if !input.open return;

    sys_stop_key_input();

    input.open = false;
    key_input_open = false;
}

#scope_file

key_input_open: bool;
