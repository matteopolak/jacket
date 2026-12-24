// test: skip_on(.WASM, reason = "a terminal needs a pseudoterminal, which wasm does not have")
// The child API under a session: the bytes come through as written, a write may take part of its text, a resize reaches
// the child, and the exit status and closing are reported.
#import "Basic";
#import "String";
#import "File";
#import "Extensions/Testing";
#import "Extensions/Terminal";

// What the child wrote from here on, up to the first time it holds `needle` or ends. The caller frees it.
read_until :: (child: *Child, needle: string) -> string {
    output: [..] u8;
    buffer: [4096] u8;

    for 0..2999 {
        n := read_child(child, buffer);

        if n < 0 break;

        for 0..n - 1 array_add(*output, buffer[it]);

        if contains(.{ output.count, output.data }, needle) break;

        if n == 0 sleep_milliseconds(2);
    }

    return .{ output.count, output.data };
}

// Whether the child's output from here on holds `needle`.
says :: (child: *Child, needle: string) -> bool {
    output := read_until(child, needle);

    defer free(output);

    return contains(output, needle);
}

exit_of :: (child: *Child) -> bool {
    buffer: [4096] u8;

    for 0..2999 {
        // Drain: a child with output nobody reads may not be able to exit.
        while read_child(child, buffer) > 0 {}

        if poll_exit(child) return true;

        sleep_milliseconds(2);
    }

    return false;
}

closed_child_takes_nothing :: (child: *Child) {
    buffer: [16] u8;
    accepted, open := write_child(child, "x");

    expect_equal(accepted, 0);
    expect(!open);
    expect(read_child(child, buffer) <= 0);
    expect(!resize_child(child, 80, 24));
    expect(!poll_exit(child));
}

#if OS == .MACOS || OS == .LINUX {
    read_child_gives_the_bytes_the_child_wrote :: () {
        child, ok := open_child("/bin/sh", "printf '\\033[31mraw\\033[0mend'");

        require(ok, "the pseudoterminal opens");
        defer close_child(*child);

        output := read_until(*child, "end");

        defer free(output);
        expect_equal(output, "\x1b[31mraw\x1b[0mend");
    } @test

    a_write_takes_what_fits_and_the_rest_can_follow :: () {
        count :: 1 << 20;
        // The child reads nothing for a second, so the first writes fill the terminal.
        child, ok := open_child("/bin/sh", "stty raw -echo; printf ready; sleep 1; head -c 1048576 | wc -c");

        require(ok);
        defer close_child(*child);
        require(says(*child, "ready"));

        text := alloc_string(count);

        defer free(text);
        memset(text.data, #char "a", count);

        sent, partial := 0, false;
        buffer: [4096] u8;
        output: [..] u8;

        defer array_free(output);

        for 0..9999 {
            if sent == count break;

            accepted, open := write_child(*child, .{ count - sent, text.data + sent });

            require(open, "the child is still reading");
            if accepted < count - sent partial = true;

            sent += accepted;

            n := read_child(*child, buffer);
            for 0..n - 1 array_add(*output, buffer[it]);

            if accepted == 0 sleep_milliseconds(2);
        }

        expect(partial, "a megabyte does not fit at once");
        expect_equal(sent, count);

        rest := read_until(*child, "1048576");

        defer free(rest);
        for rest array_add(*output, it);

        expect(contains(.{ output.count, output.data }, "1048576"), "every byte arrived");
    } @test

    a_child_sees_its_new_size :: () {
        child, ok := open_child("/bin/sh", "stty -echo; stty size; read line; stty size", 37, 9);

        require(ok);
        defer close_child(*child);
        require(says(*child, "9 37"));

        require(resize_child(*child, 61, 13));
        write_child(*child, "\n");
        expect(says(*child, "13 61"));
    } @test

    the_exit_status_is_the_childs :: () {
        child, ok := open_child("/bin/sh", "exit 7");

        require(ok);
        defer close_child(*child);
        require(exit_of(*child));
        expect(child.exited);
        expect_equal(child.status >> 8, 7);
        expect(poll_exit(*child), "it stays exited");
    } @test

    closing_ends_a_running_child :: () {
        child, ok := open_child("/bin/sh", "sleep 60");

        require(ok);
        expect(!poll_exit(*child));
        close_child(*child);
        close_child(*child);
        expect(child.pid == -1 && !child.exited);
        closed_child_takes_nothing(*child);
    } @test
}

#if OS == .WINDOWS {
    windows_read_child_gives_escape_sequences :: () {
        child, ok := open_child("cmd.exe", "echo raw-ok");

        require(ok, "the pseudoconsole opens");
        defer close_child(*child);

        output := read_until(*child, "raw-ok");

        defer free(output);
        expect(contains(output, "raw-ok"));
        expect(contains(output, "\x1b["), "the console draws with escape sequences");
    } @test

    windows_the_last_output_arrives_before_the_end :: () {
        // The console host draws after the child has ended, so one run would pass by luck.
        for 1..40 {
            child, ok := open_child("cmd.exe", "echo last-words");

            require(ok);
            defer close_child(*child);

            output: [..] u8;

            defer array_free(output);

            buffer: [256] u8;

            for 0..9999 {
                n := read_child(*child, buffer);

                if n < 0 break;

                for 0..n - 1 array_add(*output, buffer[it]);

                if n == 0 sleep_milliseconds(2);
            }

            expect(contains(.{ output.count, output.data }, "last-words"));
        }
    } @test

    windows_a_write_takes_part_of_a_long_text :: () {
        child, ok := open_child("cmd.exe", "ping -n 30 127.0.0.1 > nul");

        require(ok);
        defer close_child(*child);

        text := alloc_string(200000);

        defer free(text);
        memset(text.data, #char "a", text.count);

        accepted, open := write_child(*child, text);

        expect(open);
        expect(accepted > 0 && accepted < text.count);
    } @test

    windows_a_child_sees_its_new_size :: () {
        child, ok := open_child("cmd.exe", "", 50, 12);

        require(ok);
        defer close_child(*child);
        require(resize_child(*child, 61, 13));
        write_child(*child, "mode con\r\n");
        expect(says(*child, "61"));
    } @test

    windows_the_exit_status_and_closing :: () {
        child, ok := open_child("cmd.exe", "exit 7");

        require(ok);
        require(exit_of(*child));
        expect_equal(child.status, 7);
        close_child(*child);
        close_child(*child);
        closed_child_takes_nothing(*child);

        running, started := open_child("cmd.exe", "ping -n 30 127.0.0.1 > nul");

        require(started);
        expect(!poll_exit(*running));
        close_child(*running);
        expect(running.windows.process == null);
    } @test
}

#if OS == .WINDOWS {
    logged: string;

    remember :: (message: string, data: *void, info: Log_Info) {
        logged = copy_string(message);
    }

    a_working_folder_past_the_limit_of_windows_is_refused_with_the_reason :: (t: *Test) {
        folder := temp_dir(t);

        while folder.count <= 270 {
            folder = tprint("%/a-folder-with-a-rather-long-name", folder);
            require(make_directory_if_it_does_not_exist(folder));
        }

        defer free(logged);

        keeping := context;
        keeping.logger = remember;

        push_context keeping {
            _, ok := open_child("cmd.exe", "exit 0", directory = folder);
            expect(!ok);
        }

        expect(contains(logged, "longer than 258 characters"), "the log says why: %", logged);
    } @test
}

#if OS == .MACOS || OS == .LINUX {
    // Ours: a shell that is hung up on gets to save its history and run its traps before it is killed.
    closing_lets_the_child_handle_the_hangup :: () {
        path := "hangup-trap.txt";

        defer file_delete(path);

        child, ok := open_child("/bin/sh", tprint("trap 'echo bye > %; exit' HUP; echo ready; while :; do sleep 0.01; done", path));

        require(ok);
        expect(says(*child, "ready"));
        close_child(*child);

        written, found := read_entire_file(path, log_errors = false);

        defer free(written);
        expect(found && written == "bye\n");
    } @test
}
