# Terminal

`Extensions/Terminal` is a terminal emulator with no window, for macOS, Linux and Windows 10 version 1809 or later. `Grid` holds the screen: cells with a character, a width (two for wide characters) and attributes, the alternate screen, the cursor and a bounded ring of scrollback. `feed(grid, bytes)` runs terminal output through the streaming parser in `Extensions/Vt` and changes the grid. `Session` joins a grid to a shell running on a pseudoterminal (a pseudoconsole, ConPTY, on Windows), and never blocks: a UI frame can poll it. It is `@experimental`.

```jai,only(linux, macos)
#import "String";
Terminal :: #import "Extensions/Terminal";

session: Terminal.Session;
assert(Terminal.start_session(*session, "/bin/sh", "printf hi", 20, 4));
defer Terminal.close_session(*session);

for 0..999 {
    Terminal.pump(*session);
    if Terminal.finished(*session) break;
    sleep_milliseconds(2);
}

text := Terminal.row_text(*session.grid, 0);
defer free(text);
assert(begins_with(text, "hi"));
```

- `start_session(session, shell, command, cols, rows, directory)` starts the shell, or `shell -c command` (`/c command` for `cmd`), in `directory` when one is given, with `TERM=xterm-256color`; call it before starting other threads, since it forks. It returns false when the system cannot make the pseudoterminal (or, on Windows, has no pseudoconsole) or the program cannot start. A `directory` that cannot be entered makes the child exit with status 126 on macOS and Linux. `close_session` closes the master, ends a running child and reaps it, and is safe on a session that never started; do not copy a live `Session`, pass a pointer.
- `pump(session)` writes what input fits and reads at most 128 KiB of output a call, so a noisy child cannot starve the program; call it from a timer or the frame loop. It returns whether the screen changed. `finished` tells that the child has ended and its output is read, and `session.child` holds its `exited` flag and `status` (the native wait status on macOS and Linux, the exit code on Windows).
- `send_input`, `paste_text` (with bracketed-paste markers when the child asked) and `send_key` queue input. `send_key` encodes Enter, Backspace, Tab, Escape, the arrows (application cursor mode included), Home, End, Insert, Delete, Page Up, Page Down and Ctrl with a letter.
- `resize(session, cols, rows)` resizes the grid and tells the child (the kernel sends SIGWINCH to the foreground group); the grid keeps what overlaps and clears the scrollback.
- On Windows the child writes the escape sequences a terminal emulator reads and takes the bytes a terminal sends, so Enter is `\r`.
- `visible_cell`, `selected_text` and `scroll_view` read the screen the way a view shows it, scrolled back through the history.
- A `Session` whose `grid` is made with `make_grid` and never started is a bare screen that `feed` fills, which is how the parser is tested.

Supported controls: CR, LF, VT, FF, BS and tab; ESC index, reverse index and next line; CSI cursor movement, erase, insert and delete of characters and lines, scroll and margins; SGR with 16, 256 and RGB colours, bold, italic, underline and inverse; OSC 0 and 2 titles; DEC modes 1049 (alternate screen), 2004 (bracketed paste), 25 (cursor) and 1 (application cursor keys); status and cursor queries. Unknown CSI finals are consumed. Cell widths come from `Extensions/Unicode`: East Asian wide and emoji characters take two cells and combining marks none; combining marks are dropped and grapheme clusters are not merged.

`terminal_view(session, options)` in `Extensions/UI` shows a session as a widget: it polls the shell from a timer, follows its own size, paints cells, cursor and selection in the monospace font, and handles keys, text, paste, the wheel and a drag to select. `examples/term` is that widget in a window, and the editor example's terminal panel is the same widget in a dock pane.
