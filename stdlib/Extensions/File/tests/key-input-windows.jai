// test: only(.WINDOWS, mode = .NATIVE) timeout(120)
// Single key presses, typed into a pseudoconsole: what each arrives as, and that the console has its old mode again
// however a program that shares it ends.
#import "Basic";
#import "String";
#import "Extensions/Terminal";
F :: #import "Extensions/File";
S :: #import "System";
P :: #import "Process";
Debug :: #import "Debug";
Kernel :: #import "internal/bindings/windows-api/kernel";

main :: () {
    arguments := get_command_line_arguments();

    if arguments.count > 2 && arguments[1] == "-c" {
        child(arguments[2]);

        return;
    }

    keys_arrive_as_pressed();

    for string.["stop", "return", "exit", "crash", "debug-first", "debug-after"] ends_restored(it);

    print("ok\n");
}

keys_arrive_as_pressed :: () {
    child := start("keys");

    defer close_child(*child);

    read_until(*child, "ready");

    type :: (child: *Child, typed: string, expected: string) #expand {
        write_child(child, typed);
        said := read_until(child, ";");
        assert(contains(said, expected), "typed %, got %, not %", typed, said, expected);
    }

    type(*child, "a", "CHARACTER 97 ");
    type(*child, "é", "CHARACTER 233 ");
    type(*child, "😀", "CHARACTER 128512 ");
    type(*child, "\x01", "CHARACTER 97 ctrl");
    type(*child, "\r", "ENTER 0 ");
    type(*child, "\t", "TAB 0 ");
    type(*child, "\x7f", "BACKSPACE 0 ");
    type(*child, "\e[A", "UP 0 ");
    type(*child, "\e[1;5C", "RIGHT 0 ctrl");
    type(*child, "\e[H", "HOME 0 ");
    type(*child, "\e[3~", "DELETE 0 ");
    type(*child, "q", "CHARACTER 113 ");
    wait_for_exit(*child);
}

// The program that ends is a child of one that stays, so the console and its mode outlive it.
ends_restored :: (how: string) {
    child := start(tprint("watch-%", how));

    defer close_child(*child);

    // The pseudoconsole can deliver the last line after the watcher has ended, so wait for the line itself.
    said := read_until(*child, "verdict.");

    wait_for_exit(*child);
    assert(contains(said, "restored verdict."), "%: %", how, said);
}

child :: (how: string) {
    if starts_with(how, "watch-") {
        console := Kernel.GetStdHandle(.STD_INPUT_HANDLE);
        before, after: u32;

        assert(Kernel.GetConsoleMode(console, *before) != 0);
        P.run_command(S.get_path_of_running_executable(), "-c", slice(how, 6, how.count - 6));
        assert(Kernel.GetConsoleMode(console, *after) != 0);

        if before == after print("restored verdict.\n");
        else print("mode % became % verdict.\n", before, after);

        return;
    }

    if how == "debug-first" Debug.init();

    keys, failure := F.start_key_input();

    assert(!F.failed(failure), "%", F.describe(failure));

    if how == "debug-after" Debug.init();

    if how == "keys" {
        print("ready\n");

        while true {
            press, ok := F.read_key(*keys, 30000);

            assert(ok);
            print("% % %;\n", press.key, press.code, ifx press.ctrl then "ctrl" else "");

            if press.code == #char "q" break;
        }
    }

    if how == "stop" F.stop_key_input(*keys);
    if how == "exit" exit(0);

    if how == "crash" || how == "debug-first" || how == "debug-after" {
        // An address far from null: the check for null pointers ends the program with `exit`, not an exception.
        nothing := cast(*int) 0x1234_0000_0000;

        nothing.* = 1;
    }
}

start :: (how: string) -> Child {
    child, ok := open_child(S.get_path_of_running_executable(), how, cols = 200);

    assert(ok);

    return child;
}

// What the child writes up to the first `needle`, or until it ends.
read_until :: (child: *Child, needle: string) -> string {
    output: String_Builder;
    buffer: [1024] u8;

    for 0..9999 {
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

    for 0..29999 {
        n := read_child(child, buffer);

        if n < 0 break;

        append(*output, buffer.data, n);

        if n == 0 {
            if poll_exit(child) break;

            sleep_milliseconds(2);
        }
    }

    return builder_to_string(*output);
}

// Ours: the console is a pseudoconsole this test opens.
//= stdout
//| ok
