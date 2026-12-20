# Changing Terminal

Notes for changing the code behind [Terminal](../../../extensions/terminal.md).

- `grid.jai` holds the screen and its operations, `parser.jai` turns `Extensions/Vt` actions into grid changes, `session.jai` is the public `Session`, and `child.jai` (with `child-windows.jai`) runs the shell on a pseudoterminal. Only the names the docs list are exported; the rest is `#scope_module`.
- The platform calls for the pseudoterminal are behind `#scope_file` at the bottom of `child.jai`. Windows is a ConPTY branch with the same five procedures (`open_child`, `read_child`, `write_child`, `resize_child`, `close_child`) and `poll_child`.
- Add sequences in `parser.jai`, with byte-stream snapshots in `tests/parser.jai`. Wide-cell invariants belong in `grid.jai`.
- Depends on `Basic`, `Extensions/Vt`, `Extensions/Unicode` and the POSIX libc.
- Tests: `jacket test --path stdlib/Extensions/Terminal` (spawns `/bin/sh`). The widget that paints a session is `terminal_view` in `Extensions/UI`, tested in `UI/tests/terminal-view.jai`.
