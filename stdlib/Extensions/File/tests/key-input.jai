// test: only(.LINUX, mode = .NATIVE) only(.X64,.ARM64) timeout(90)
// Single key presses, typed into a pseudoterminal: what each arrives as, and that the terminal has its old mode again
// however the program ends, with `Debug`'s crash handler and `Io.catch_interrupts` installed before or after.
#import "Basic";
#import "String";
#import "Extensions/Terminal";
F :: #import "Extensions/File";
S :: #import "System";
Debug :: #import "Debug";
Io :: #import "Extensions/Io";
Terminal_Modes :: #import "internal/bindings/posix/terminal";

main :: () {
    arguments := get_command_line_arguments();

    if arguments.count > 2 && arguments[1] == "-c" {
        child(arguments[2]);

        return;
    }

    keys_arrive_as_pressed();

    for string.["stop", "exit", "crash", "debug-first", "debug-after", "debug-restart", "terminate"] {
        ends_cooked(it);
    }

    for string.["io-first", "io-after"] interrupt_is_the_programs(it);

    not_a_terminal();
    print("ok\n");
}

keys_arrive_as_pressed :: () {
    child := start("keys");

    defer close_child(*child);

    read_until(*child, "ready");
    all_output: string;

    type :: (child: *Child, typed: string, expected: string) #expand {
        write_child(child, typed);
        said := read_until(child, "\n");
        `all_output = join(all_output, said);
        assert(contains(said, expected), "typed %, got %, not %", typed, said, expected);
    }

    type(*child, "a", "CHARACTER 97 ;");
    type(*child, "Q", "CHARACTER 81 ;");
    type(*child, "é", "CHARACTER 233 ;");
    type(*child, "😀", "CHARACTER 128512 ;");
    type(*child, "\x01", "CHARACTER 97 ctrl;");
    type(*child, "\x13", "CHARACTER 115 ctrl;");
    type(*child, "\r", "ENTER 0 ;");
    type(*child, "\t", "TAB 0 ;");
    type(*child, "\x7f", "BACKSPACE 0 ;");
    type(*child, "\e[A", "UP 0 ;");
    type(*child, "\eOB", "DOWN 0 ;");
    type(*child, "\e[1;5C", "RIGHT 0 ctrl;");
    type(*child, "\e[1;2D", "LEFT 0 shift;");
    type(*child, "\e[H", "HOME 0 ;");
    type(*child, "\e[4~", "END 0 ;");
    type(*child, "\e[5~", "PAGE_UP 0 ;");
    type(*child, "\e[6~", "PAGE_DOWN 0 ;");
    type(*child, "\e[2~", "INSERT 0 ;");
    type(*child, "\e[3;3~", "DELETE 0 alt;");
    type(*child, "\e[Z", "TAB 0 shift;");
    type(*child, "\ex", "CHARACTER 120 alt;");
    // A function key has no name, so the key after it is what arrives.
    type(*child, "\e[15~z", "CHARACTER 122 ;");
    type(*child, "\e", "ESCAPE 0 ;");

    // Nothing typed was echoed: the program prints code points, never the character.
    wait_for_exit(*child);
    assert(!contains(all_output, "é"), "%", all_output);
}

ends_cooked :: (how: string) {
    child := start(how);

    defer close_child(*child);

    read_until(*child, "ready");
    assert(!cooked(*child), "%: the terminal is not raw while key input is open", how);

    write_child(*child, "x");
    after := wait_for_exit(*child);

    assert(restored(after), "%: the terminal stayed raw. %", how, after);
}

interrupt_is_the_programs :: (how: string) {
    child := start(how);

    defer close_child(*child);

    read_until(*child, "ready");
    write_child(*child, "\x03");

    // The program goes on to say so, and the terminal is restored when it stops the key input.
    after := wait_for_exit(*child);

    assert(contains(after, "caught") && restored(after), "%: %", how, after);
}

not_a_terminal :: () {
    P :: #import "Process";

    ran, result := P.run_command(S.get_path_of_running_executable(), "-c", "pipe", capture_and_return_output = true);
    assert(ran.type == .EXITED && contains(result, "UNSUPPORTED"), "%", result);
}

child :: (how: string) {
    if how == "pipe" {
        _, failure := F.start_key_input();
        print("%\n", failure.error);

        return;
    }

    if how == "debug-first" Debug.init();
    if how == "io-first" Io.catch_interrupts();

    keys, failure := F.start_key_input();

    assert(!F.failed(failure), "%", F.describe(failure));

    if how == "debug-after" Debug.init();
    if how == "io-after" Io.catch_interrupts();

    if how == "debug-restart" {
        Debug.init();
        F.stop_key_input(*keys);
        keys = F.start_key_input();
    }

    print("ready\n");

    if how == "keys" {
        while true {
            press, ok := F.read_key(*keys, 20000);
            assert(ok);
            print("% % %;\n", press.key, press.code, ifx press.ctrl then "ctrl" else ifx press.alt then "alt" else ifx press.shift then "shift" else "");

            if press.key == .ESCAPE break;
        }

        F.stop_key_input(*keys);

        return;
    }

    if how == "io-first" || how == "io-after" {
        // Ctrl+C can arrive before the wait starts, so the wait is short and the flag is what ends it.
        for 1..400 {
            press, ok := F.read_key(*keys, 50);
            assert(!ok, "read_key returned %", press);

            if Io.interrupted() break;
        }

        assert(Io.interrupted());
        print("caught\n");
        F.stop_key_input(*keys);

        return;
    }

    press, ok := F.read_key(*keys, 20000);

    assert(ok);

    if how == "stop" F.stop_key_input(*keys);
    if how == "exit" exit(0);

    if how == "terminate" {
        Signals :: #import "internal/bindings/posix/signals";
        Signals.raise(Signals.SIGTERM);
    }

    if how != "stop" {
        // An address far from null: the check for null pointers ends the program with `exit`, not a signal.
        nothing := cast(*int) 0x1234_0000_0000;
        nothing.* = 1;
    }
}

// A shell leads the session and prints the terminal's mode once the program has ended: Linux resets the mode of a
// pseudoterminal when its session's leader exits, which would hide a mode left behind.
start :: (how: string) -> Child {
    command := tprint("trap : INT; '%' -c %; echo after; stty -a", S.get_path_of_running_executable(), how);
    child, ok := open_child("/bin/sh", command);
    assert(ok);

    return child;
}

// Whether the terminal is in the raw mode, read while the program waits for a key.
cooked :: (child: *Child) -> bool {
    mode: Terminal_Modes.termios;
    assert(Terminal_Modes.tcgetattr(child.fd, *mode) == 0);

    wanted := Terminal_Modes.ICANON | Terminal_Modes.ECHO;

    return (mode.c_lflag & cast(u32) wanted) == cast(u32) wanted;
}

// Whether what `stty -a` printed after the program has both line input and echo on.
restored :: (said: string) -> bool {
    found, _, after := split_from_left(said, "after");

    return found && contains(after, " icanon ") && contains(after, " echo ");
}

// What the child writes up to the first `needle`, or until it ends.
read_until :: (child: *Child, needle: string) -> string {
    output: String_Builder;
    buffer: [1024] u8;

    for 0..4999 {
        n := read_child(child, buffer);

        if n < 0 break;

        append(*output, buffer.data, n);

        if contains(builder_to_string(*output, do_reset = false), needle) break;

        if n == 0 sleep_milliseconds(2);
    }

    return builder_to_string(*output);
}

wait_for_exit :: (child: *Child) -> string {
    output: String_Builder;
    buffer: [1024] u8;

    for 0..4999 {
        while true {
            n := read_child(child, buffer);

            if n <= 0 break;

            append(*output, buffer.data, n);
        }

        if poll_exit(child) return builder_to_string(*output);

        sleep_milliseconds(2);
    }

    assert(false, "the child did not exit");

    return "";
}

// Ours: the terminal is a pseudoterminal this test opens.
//= stdout
//| ok
