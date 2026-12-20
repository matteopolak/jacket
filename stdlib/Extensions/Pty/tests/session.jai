#if OS == .MACOS || OS == .LINUX {
    #import "Basic";
    #import "String";
    #import "Extensions/Testing";
    #import "Extensions/Pty";
    #import "System";

    the_child_starts_in_the_directory_it_was_given :: () {
        s, ok := open_session("/bin/sh", "pwd", 40, 9, "/");

        require(ok, "PTY opens");
        defer close_session(*s);
        output: String_Builder;
        buffer: [1024] u8;

        for 0..499 {
            n := read_session(*s, buffer);
            if n > 0 append(*output, buffer.data, n);
            if n < 0 break;

            sleep_milliseconds(2);
        }

        text := builder_to_string(*output);

        defer free(text);
        expect(begins_with(text, "/\r\n"), text);
    } @test

    real_pty_output_and_resize :: () {
        s, ok := open_session("/bin/sh", "stty size; printf '\\033[31mpty-ok\\033[0m'", 37, 9);

        require(ok, "PTY opens");
        defer close_session(*s);
        require(resize_session(*s, 37, 9));
        output: String_Builder;
        buffer: [1024] u8;
        ended := false;

        for 0..499 {
            n := read_session(*s, buffer);
            if n > 0 append(*output, buffer.data, n);

            if n < 0 {
                ended = true;
                break;
            }

            sleep_milliseconds(2);
        }

        text := builder_to_string(*output);

        defer free(text);
        expect(ended, "child closes output within one second");
        expect(contains(text, "9 37"), text);
        expect(contains(text, "\x1b[31mpty-ok\x1b[0m"), text);

        for 0..99 {
            if poll_exit(*s) break;
            sleep_milliseconds(2);
        }

        expect(s.exited && s.status == 0);
    } @test
}

#if OS == .MACOS || OS == .LINUX {
    collect_until :: (s: *Session, needle: string) -> string {
        bytes: [..] u8;

        defer array_free(bytes);
        buffer: [1024] u8;

        for 0..999 {
            n := read_session(s, buffer);
            if n < 0 break;
            if n > 0 for i: 0..n - 1 array_add(*bytes, buffer[i]);

            text := string.{ bytes.count, bytes.data };
            if contains(text, needle) return copy_string(text);

            sleep_milliseconds(2);
        }

        return copy_string(.{ bytes.count, bytes.data });
    }

    input_and_foreground_resize_signal :: () {
        s, ok := open_session("/bin/sh", "stty -echo; printf 'ready:%s\\n' \"$TERM\"; read line; printf 'input:%s\\n' \"$line\"; trap 'stty size; exit 0' WINCH; printf armed; while :; do sleep 0.02; done", 20, 4);

        require(ok);
        defer close_session(*s);
        ready := collect_until(*s, "ready:xterm-256color");

        defer free(ready);
        require(contains(ready, "ready:xterm-256color"), ready);
        expect_equal(write_session(*s, "hello\n"), 6);
        armed := collect_until(*s, "armed");

        defer free(armed);
        require(contains(armed, "input:hello"), armed);
        require(contains(armed, "armed"), armed);
        require(resize_session(*s, 61, 13));
        resized := collect_until(*s, "13 61");

        defer free(resized);
        expect(contains(resized, "13 61"), resized);
    } @test

    rejects_bad_sizes_without_opening_a_child :: () {
        s, ok := open_session("/bin/sh", "exit", 0, 24);
        expect(!ok && s.fd == -1 && s.pid == -1);
        close_session(*s);
        close_session(*s);
    } @test
}

#if OS == .WINDOWS {
    #import "Basic";
    #import "String";
    #import "Extensions/Testing";
    #import "Extensions/Pty";
    #import "System";

    // Everything the session writes until `needle` shows up (or, with an empty one, until it ends).
    windows_collect :: (s: *Session, needle: string) -> string {
        bytes: [..] u8;

        defer array_free(bytes);
        buffer: [1024] u8;

        for 0..2999 {
            n := read_session(s, buffer);
            if n < 0 break;
            if n > 0 for i: 0..n - 1 array_add(*bytes, buffer[i]);

            text := string.{ bytes.count, bytes.data };
            if needle.count && contains(text, needle) return copy_string(text);

            sleep_milliseconds(2);
        }

        return copy_string(.{ bytes.count, bytes.data });
    }

    windows_child_output_and_exit_code :: () {
        s, ok := open_session("cmd.exe", "echo pty-ok & exit 3", 40, 9);

        require(ok, "the pseudoconsole opens");
        defer close_session(*s);
        text := windows_collect(*s, "");

        defer free(text);
        expect(contains(text, "pty-ok"), text);

        for 0..99 {
            if poll_exit(*s) break;
            sleep_milliseconds(2);
        }

        expect(s.exited);
        expect_equal(s.status, 3);
    } @test

    windows_input_and_resize :: () {
        s, ok := open_session("cmd.exe", "", 50, 12);

        require(ok);
        defer close_session(*s);
        require(resize_session(*s, 61, 13));
        expect_equal(write_session(*s, "echo typed-%OS%\r\n"), 17);
        typed := windows_collect(*s, "typed-Windows_NT");

        defer free(typed);
        expect(contains(typed, "typed-Windows_NT"), typed);
        expect_equal(write_session(*s, "mode con\r\n"), 10);
        mode := windows_collect(*s, "61");

        defer free(mode);
        expect(contains(mode, "61"), mode);
        expect_equal(write_session(*s, "exit\r\n"), 6);

        for 0..499 {
            if poll_exit(*s) break;
            sleep_milliseconds(2);
        }

        expect(s.exited);
    } @test

    windows_close_ends_a_running_child :: () {
        s, ok := open_session("cmd.exe", "ping -n 30 127.0.0.1 > nul", 40, 9);

        require(ok);
        expect(!poll_exit(*s));
        close_session(*s);
        close_session(*s);
        expect(s.windows.process == null);
    } @test

    windows_rejects_bad_sizes_and_missing_programs :: () {
        s, ok := open_session("cmd.exe", "exit", 0, 24);

        expect(!ok);
        close_session(*s);

        s, ok = open_session("C:\\no-such-folder\\no-such-program.exe", "", 40, 9);
        expect(!ok);
        close_session(*s);
    } @test
}
