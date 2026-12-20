# Terminal

`Extensions/Terminal` is a terminal emulator with no window. `Grid` holds the screen: cells with a character, a width (two for wide characters) and attributes, the alternate screen, the cursor and a bounded ring of scrollback. `feed(grid, bytes)` runs terminal output through the streaming parser in `Extensions/Vt` and changes the grid. `Session` joins a grid to a child process on a pseudoterminal from `Extensions/Pty`.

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

- `start_session(session, shell, command, cols, rows, directory)` starts the shell, or `shell -c command`, in `directory` when one is given. `close_session` ends it and frees the screen.
- `pump(session)` writes queued input and reads at most 128 KiB of output a call, so a noisy child cannot starve the program. Call it from a timer or the frame loop; it returns whether the screen changed. `finished` tells that the child has ended and its output is read.
- `send_input`, `paste_text` (with bracketed-paste markers when the child asked) and `send_key` queue input. `send_key` encodes Enter, Backspace, Tab, Escape, the arrows (application cursor mode included), Home, End, Insert, Delete, Page Up, Page Down and Ctrl with a letter.
- `resize(session, cols, rows)` resizes the grid and tells the child; the grid keeps what overlaps and clears the scrollback.
- `visible_cell`, `selected_text` and `scroll_view` read the screen the way a view shows it, scrolled back through the history.
- A `Session` whose `grid` is made with `make_grid` and never started is a bare screen that `feed` fills, which is how the parser is tested.

Supported controls: CR, LF, VT, FF, BS and tab; ESC index, reverse index and next line; CSI cursor movement, erase, insert and delete of characters and lines, scroll and margins; SGR with 16, 256 and RGB colours, bold, italic, underline and inverse; OSC 0 and 2 titles; DEC modes 1049 (alternate screen), 2004 (bracketed paste), 25 (cursor) and 1 (application cursor keys); status and cursor queries. Unknown CSI finals are consumed. Cell widths come from `Extensions/Unicode`: East Asian wide and emoji characters take two cells and combining marks none; combining marks are dropped and grapheme clusters are not merged.

`terminal_view(session, options)` in `Extensions/UI` shows a session as a widget: it polls the shell from a timer, follows its own size, paints cells, cursor and selection in the monospace font, and handles keys, text, paste, the wheel and a drag to select. `examples/term` is that widget in a window, and the editor example's terminal panel is the same widget in a dock pane.
