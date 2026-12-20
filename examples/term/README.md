# term

A small terminal emulator for macOS, Linux and Windows. It runs `$SHELL` (`%COMSPEC%` on Windows, through ConPTY) on a real pseudoterminal, with `Extensions/Terminal` for the screen and `terminal_view` from `Extensions/UI` to paint it.

```sh
jaic examples/term/main.jai -exe "$T/term"
"$T/term"                              # interactive $SHELL, /bin/sh if unset
"$T/term" -c 'printf "\033[31mred\033[0m\n"'
(cd examples/term && jacket test -j 3)
T=/path/to/external/build sh examples/term/tools/smoke.sh
```

| Flag | Meaning |
| --- | --- |
| `-c`, `--command TEXT` | Run `/bin/sh -c TEXT` instead of the interactive shell. |
| `--smoke` | Run a bounded headless session through a real PTY and check the grid, glyph display list, selection and paste. |
| `--frame PATH` | With `--smoke`, also render offscreen, check a background pixel and write a PNG if a GPU is available. |

Drag with the left mouse button to select; Cmd+C/V on macOS or Ctrl+Shift+C/V on Linux copies/pastes through `Clipboard` via UI hooks. The wheel browses up to 2,000 history rows. Typing returns to the live screen. Ctrl+A–Z sends control bytes; Enter, Backspace, Tab, Escape, arrows, Home/End, Insert/Delete and Page Up/Down send terminal sequences. Closing the window closes the PTY and reaps the shell. The window closes after the shell exits and its output has drained.

## How it works

The program is a title and one widget. `Extensions/Terminal` owns the screen (streaming UTF-8 decoding, VT parsing, attributes, primary and alternate grids, a bounded ring of scrollback) and the shell session on a pseudoterminal from `Extensions/Pty`. `terminal_view` in `Extensions/UI` paints a session and routes keys, text, the wheel and drag selection to it; see `docs/extensions/terminal.md` for what both do and the controls the parser supports. `terminal.jai` here only builds the window: a title bound to the screen's title and a `terminal_view` whose `on_exit` closes the window.

## How to change it

Add sequences in `stdlib/Extensions/Terminal/parser.jai`, with byte-stream snapshots in `stdlib/Extensions/Terminal/tests/parser.jai`. Grid operations and wide-cell invariants belong in `grid.jai` there. Keys, painting and selection live in `stdlib/Extensions/UI/terminal_view.jai`, with their tests in `UI/tests/terminal-view.jai`. Keep PTY lifecycle changes in `stdlib/Extensions/Pty`, with tests in that module. Its allocation is intended before other threads start because `ptsname` and inherited environment strings are borrowed during setup.

## Configuration and dependencies

Builds need the repository compiler and standard library, FreeType, and the UI/WebGPU native libraries. Interactive use needs a native display and GPU; headless parser/PTY checks do not. UI chooses system fonts; its `JAI_UI_FONT` and `JAI_UI_MONO_FONT` overrides also apply here. `$SHELL` must be an executable path. `T` sets the smoke build directory (a removed temporary directory when unset), `JAIC` selects its compiler, `FRAME` selects its PNG path, and `JACKET_NEEDS=gpu` makes an unavailable adapter fail the smoke.

The smoke script probes for a real PTY and skips when the device is unavailable. Missing GPUs skip only the GPU path; a successful adapter must pass readback and PNG checks. Tests generate their byte streams and shell output, with no external assets.
