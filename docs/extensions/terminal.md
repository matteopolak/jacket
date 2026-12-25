# Terminal

`Extensions/Terminal` is a terminal emulator without a window, for macOS, Linux and Windows 10 1809 or later. `Grid` holds the screen (cells with a character, a width of one or two and attributes, the alternate screen, the cursor and a bounded ring of scrollback), `feed(grid, bytes)` runs output through [Vt](vt.md)'s streaming parser, and `Session` joins a grid to a shell on a pseudoterminal (ConPTY on Windows) and never blocks, so a UI frame can poll it. It's `@experimental`.

```jai
#import "Basic";
#import "String";
Terminal :: #import "Extensions/Terminal";

main :: () {
    session: Terminal.Session;
    started := Terminal.start_session(*session, "/bin/sh", "printf 'hi\nthere'", 20, 4);
    assert(started);
    defer Terminal.close_session(*session);

    while !Terminal.finished(*session) {
        Terminal.pump(*session);
        sleep_milliseconds(2);
    }

    for 0..1 {
        text := Terminal.row_text(*session.grid, it);
        print("[%]\n", trim_right(text));
        free(text);
    }
}
```

```text
[hi]
[there]
```

The shell here is `/bin/sh`, so this program is for Unix; `start_session` takes `cmd` on Windows.

`start_session(session, shell, command, cols, rows, directory)` starts the shell, or `shell -c command` (`/c command` for `cmd`), in `directory` if given, with `TERM=xterm-256color`; call it before starting threads, since it forks. It returns false when there's no pseudoterminal (or pseudoconsole) or the program can't start, and a directory that can't be entered makes the child exit with 126 on macOS and Linux. `close_session` closes the master, ends and reaps a running child and is safe on a session never started, and a live `Session` mustn't be copied. `pump` writes what input fits and reads at most 128 KiB of output a call, so a noisy child can't starve the program, returning whether the screen changed. `finished` says the child ended and its output is read, and `session.child` has `exited` and `status` (the native wait status, or the exit code on Windows).

`send_input`, `paste_text` (with bracketed-paste markers when the child asked) and `send_key` queue input, `send_key` encoding Enter, Backspace, Tab, Escape, arrows (application cursor mode included), Home, End, Insert, Delete, Page Up, Page Down and Ctrl with a letter. On Windows the child reads and writes the same sequences as a terminal, so Enter is `\r`. `resize(session, cols, rows)` resizes the grid and tells the child (SIGWINCH to the foreground group), keeping what overlaps (a change of width clears scrollback), and `visible_cell`, `selected_text` and `scroll_view` read the screen as a view shows it, scrolled back through history. `selection_start` and `selection_end` count cells from the first row of the session, so a selection stays on its text; `shown_cell` gives the number of a cell on screen. A `Session` whose grid is from `make_grid` and never started is a bare screen `feed` fills, which is how the parser is tested.

Supported controls are CR, LF, VT, FF, BS, tab, SO and SI, and ESC index, reverse index, next line and the G0 and G1 designations of ASCII and the DEC line drawing set. Also supported are CSI cursor movement, erase, insert and delete of characters and lines, scroll and margins, repeat of the preceding character (at most a screenful) and back tab; SGR with 16, 256 and RGB colours, bold, italic, underline and inverse; OSC 0 and 2 titles; DEC modes 1049 (alternate screen), 2004 (bracketed paste), 25 (cursor) and 1 (application cursor keys); and status and cursor queries, unknown CSI finals being consumed. Widths come from [Unicode](unicode.md): East Asian wide and emoji characters take two cells, combining marks none and are dropped, and grapheme clusters aren't merged.

## The child alone

A program that wants the terminal's bytes itself, to log them or to send them somewhere else, runs a `Child` without a grid. It's what a `Session` runs on.

```jai
#import "Basic";
Terminal :: #import "Extensions/Terminal";

main :: () {
    child, started := Terminal.open_child("/bin/sh", "read name; printf 'hello %s' \"$name\" > /dev/null; exit 3");
    assert(started);
    defer Terminal.close_child(*child);

    text := "world\n";
    sent := 0;
    buffer: [256] u8;

    while !Terminal.poll_exit(*child) {
        if sent < text.count {
            accepted, open := Terminal.write_child(*child, .{ text.count - sent, text.data + sent });
            if open sent += accepted;
        }

        while Terminal.read_child(*child, buffer) > 0 {}
        sleep_milliseconds(2);
    }

    print("exit %\n", child.status >> 8);
}
```

```text
exit 3
```

| Procedure | What it does |
|---|---|
| `open_child(shell, command, cols, rows, directory)` | Starts the shell as `start_session` does, returning the `Child` and whether it started. |
| `read_child(child, buffer)` | Returns the bytes read, 0 when nothing is waiting, or -1 at the end. |
| `write_child(child, text)` | Returns `accepted`, the bytes taken (perhaps fewer than `text` has), and `open`, false once the child takes no more. |
| `resize_child(child, cols, rows)` | Tells the child its new size. |
| `poll_exit(child)` | Returns whether the child has exited, after which `child.status` holds its status. |
| `close_child(child)` | Ends a running child and frees the terminal; safe on an empty `Child`. |

None of them waits. Read while you retry a write, since a child busy writing reads nothing until its output is read. `child.pid`, `child.exited` and `child.status` are yours to read; the other fields belong to the module. Don't read a `Session`'s child that `pump` also reads.

## Views

`terminal_view(session, options)` in [UI](ui.md) shows a session as a widget that polls from a timer, follows its own size, paints cells, cursor and selection in the monospace font and handles keys, text, paste, the wheel and drag selection. `examples/term` is that widget in a window, and the editor example's terminal panel is the same one in a dock pane.
