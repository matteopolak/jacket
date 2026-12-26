// test: skip_on(.WASM, reason = "a terminal needs a pseudoterminal, which wasm does not have")
// Sessions on a real pseudoterminal (a pseudoconsole on Windows): output reaches the grid, input and resizes reach the child,
// and a session can start in a folder.
#import "Basic";
#import "String";
#import "Extensions/Testing";
#import "Extensions/Terminal";
#import "System";

// Run the session until its child has ended and its output is read.
run_to_the_end :: (session: *Session) {
    for 0..2999 {
        pump(session);

        if finished(session) return;

        sleep_milliseconds(2);
    }
}

// Whether any row of the screen holds `needle`.
screen_has :: (session: *Session, needle: string) -> bool {
    for row: 0..session.grid.rows - 1 {
        text := row_text(*session.grid, row);

        defer free(text);
        if contains(text, needle) return true;
    }

    return false;
}

// Run the session until the screen shows `needle`.
wait_for :: (session: *Session, needle: string) -> bool {
    for 0..2999 {
        pump(session);

        if screen_has(session, needle) return true;

        sleep_milliseconds(2);
    }

    return false;
}

// Ours: a paste must not end its own bracket or signal the program, or the rest of it would run as typed.
pasted_control_characters_are_dropped :: () {
    session: Session;
    session.grid = make_grid(10, 2);
    defer close_session(*session);

    paste_text(*session, "a\x1b[201~b\x03c\x00\x7f\xc2\x9bd\te\r\nf \u00e9\u00a0");
    expect_equal(string.{ session.pending.count, session.pending.data }, "a[201~bcd\te\r\nf \u00e9\u00a0");

    session.pending.count = 0;
    feed(*session.grid, "\x1b[?2004h");
    paste_text(*session, "x\x1b[201~\ny");
    expect_equal(string.{ session.pending.count, session.pending.data }, "\x1b[200~x[201~\ny\x1b[201~");
} @test

// Ours: there is no screen below one cell.
a_size_below_one_cell_is_refused :: () {
    session: Session;
    session.grid = make_grid(10, 3);
    defer close_session(*session);

    expect(!resize(*session, 0, 3));
    expect(!resize(*session, 10, 0));
    expect(!resize(*session, -1, -1));
    expect(session.grid.cols == 10 && session.grid.rows == 3);
} @test

// Ours: a view left scrolled back over a cleared scrollback reads the screen.
a_view_over_a_cleared_scrollback_shows_the_screen :: () {
    session: Session;
    session.grid = make_grid(10, 3);
    defer close_session(*session);

    for 1..20 feed(*session.grid, "a\r\n");

    feed(*session.grid, "z");
    scroll_view(*session, 5);
    feed(*session.grid, "\x1b[3J");
    expect_equal(visible_cell(*session, 0).code, cast(u32) #char "a");
    expect_equal(visible_cell(*session, 20).code, cast(u32) #char "z");
} @test

#if OS == .MACOS || OS == .LINUX {
    output_and_resize_reach_the_grid :: () {
        session: Session;

        require(start_session(*session, "/bin/sh", "stty size; printf '\\033[31mpty-ok\\033[0m'", 37, 9), "the pseudoterminal opens");
        defer close_session(*session);
        run_to_the_end(*session);

        size := row_text(*session.grid, 0);
        output := row_text(*session.grid, 1);

        defer free(size);
        defer free(output);
        expect(begins_with(size, "9 37"), size);
        expect(begins_with(output, "pty-ok"), output);
        expect_equal(session.grid.cells[37].attr.fg, palette(1));
        expect(session.child.exited && session.child.status == 0);
    } @test

    the_child_starts_in_the_directory_it_was_given :: () {
        session: Session;

        require(start_session(*session, "/bin/sh", "pwd", 40, 9, "/"), "the pseudoterminal opens");
        defer close_session(*session);
        run_to_the_end(*session);

        first := row_text(*session.grid, 0);

        defer free(first);
        expect(begins_with(first, "/ "), first);
    } @test

    input_and_foreground_resize_signal :: () {
        session: Session;

        require(start_session(*session, "/bin/sh", "stty -echo; printf 'ready:%s\\n' \"$TERM\"; read line; printf 'input:%s\\n' \"$line\"; trap 'stty size; exit 0' WINCH; printf armed; while :; do sleep 0.02; done", 80, 24));
        defer close_session(*session);
        require(wait_for(*session, "ready:xterm-256color"));

        send_input(*session, "hello\n");
        require(wait_for(*session, "input:hello"));
        require(wait_for(*session, "armed"));

        // The child hears the resize as a signal and prints the size it now sees.
        require(resize(*session, 61, 13));
        expect(wait_for(*session, "13 61"));
    } @test

    // Ours: replies to a child that asks and never reads are bounded, like the grid's reply queue.
    queries_nobody_reads_do_not_pile_up :: () {
        session: Session;

        // `\033[6n` eight at a time, for ever, on a terminal that takes input byte by byte.
        require(start_session(*session, "/bin/sh", "stty raw -echo; q=$(printf '\\033[6n'); while :; do printf '%s' $q$q$q$q$q$q$q$q; done", 80, 24));
        defer close_session(*session);

        most := 0;

        // A few pumps already read thousands of queries, far more replies than the child's input holds.
        for 0..99 {
            pump(*session);
            most = max(most, session.pending.count);
            sleep_milliseconds(1);
        }

        expect(most > 0 && most <= 8192, tprint("% bytes waiting", most));
    } @test

    // Ours: only the user's input returns a scrolled view to the live screen, not the terminal's replies.
    a_query_reply_leaves_the_view_scrolled_back :: () {
        session: Session;

        require(start_session(*session, "/bin/sh", "stty -echo; seq 50; printf ready; sleep 0.5; printf '\\033[6n asked'; sleep 1", 20, 5));
        defer close_session(*session);
        require(wait_for(*session, "ready"));
        require(scroll_view(*session, 10));
        require(wait_for(*session, "asked"));

        // The reply is queued by the pump that read the query and written by the next.
        pump(*session);
        pump(*session);
        expect_equal(session.view_back, 10);
    } @test

    rejects_bad_sizes_without_starting_a_child :: () {
        session: Session;

        expect(!start_session(*session, "/bin/sh", "exit", 0, 24));
        expect(session.child.fd == -1 && session.child.pid == -1);

        // Closing what never started, twice, is safe.
        close_session(*session);
        close_session(*session);
    } @test
}

#if OS == .WINDOWS {
    windows_child_output_and_exit_code :: () {
        session: Session;

        require(start_session(*session, "cmd.exe", "echo pty-ok & exit 3", 40, 9), "the pseudoconsole opens");
        defer close_session(*session);
        run_to_the_end(*session);

        expect(screen_has(*session, "pty-ok"));
        expect(session.child.exited);
        expect_equal(session.child.status, 3);
    } @test

    windows_input_and_resize :: () {
        session: Session;

        require(start_session(*session, "cmd.exe", "", 50, 12));
        defer close_session(*session);
        require(resize(*session, 61, 13));
        send_input(*session, "echo typed-%OS%\r\n");
        require(wait_for(*session, "typed-Windows_NT"));

        send_input(*session, "exit\r\n");
        run_to_the_end(*session);
        expect(session.child.exited);
    } @test

    windows_close_ends_a_running_child :: () {
        session: Session;

        require(start_session(*session, "cmd.exe", "ping -n 30 127.0.0.1 > nul", 40, 9));
        pump(*session);
        expect(!session.child.exited);
        close_session(*session);
        close_session(*session);
        expect(session.child.windows.process == null);
    } @test

    windows_rejects_bad_sizes_and_missing_programs :: () {
        session: Session;

        expect(!start_session(*session, "cmd.exe", "exit", 0, 24));
        close_session(*session);

        expect(!start_session(*session, "C:\\no-such-folder\\no-such-program.exe", "", 40, 9));
        close_session(*session);
    } @test
}

// Ours: function keys and Shift+Tab send what `xterm-256color` says they do.
function_keys_and_back_tab_send_their_sequences :: () {
    session: Session;
    session.grid = make_grid(6, 2);
    defer close_session(*session);

    session.grid.application_cursor = true;
    expect(send_key(*session, .F1));
    expect(send_key(*session, .F5));
    expect(send_key(*session, .F12));
    expect(send_key(*session, .TAB, shift = true));
    expect_equal(string.{ session.pending.count, session.pending.data }, "\x1bOP\x1b[15~\x1b[24~\x1b[Z");
} @test
#if OS == .MACOS || OS == .LINUX {
    // Ours: a query answered for the child is not typing, so it leaves a scrolled-back view where it is, and rows
    // that arrive do not move what that view shows.
    a_scrolled_back_view_stays_on_its_text :: () {
        session: Session;

        require(start_session(*session, "/bin/sh", "printf 'one\\ntwo\\nsix\\nten'; read x; printf '\\033[6nmore\\nlast'; sleep 1", 20, 2), "the pseudoterminal opens");
        defer close_session(*session);
        require(wait_for(*session, "ten"));
        send_input(*session, "\n");
        expect(scroll_view(*session, 1));

        shown := visible_cell(*session, 0).code;

        require(wait_for(*session, "last"));
        expect(session.view_back > 1);
        expect_equal(visible_cell(*session, 0).code, shown);
    } @test
}
