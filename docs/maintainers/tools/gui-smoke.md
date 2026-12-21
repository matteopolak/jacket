# Driving the windowed examples with real input

`tools/gui_smoke/gui_smoke.py` builds each example that opens a window, starts it, and sends it the operating system's own input: pointer moves, clicks, drags, wheel turns, keys, text, resizes, focus changes and a close. A program sees the messages a person would cause (`WM_NCHITTEST`, `WM_SETCURSOR`, `WM_MOUSEMOVE`, `WM_CHAR` on Windows), so code that no test reaches with synthetic events runs.

```sh
python3 tools/gui_smoke/gui_smoke.py --jaic target/release/jaic                   # every example for this OS
python3 tools/gui_smoke/gui_smoke.py --jaic target/release/jaic --app ui-gallery --seed 12
python3 tools/gui_smoke/gui_smoke.py --jaic target/release/jaic --list
python3 tools/gui_smoke/gui_smoke.py --jaic target/release/jaic --file my_window_program.jai   # any program of your own
```

Run it on a desktop you are not using: it moves the real pointer and types into the window it started. On Linux run it under `xvfb-run -a -s "-screen 0 1280x1024x24"`. A run prints `PASS` or `FAIL` for each app, the last steps of a failure and where its logs are (`--work`, default a folder under `$TMPDIR`): `build.log`, `stdout.log`, `stderr.log` and `steps.log`, the plan as it ran.

## What a run does

1. Builds the example with `--jaic` (`--mode direct` and `--mode o2` build with `-backend direct` and `-O2`; `--build-arg` adds any other argument).
2. Starts it with the arguments in `apps.py`, with `--dlls` folders on `PATH` and, for OpenGL examples, `opengl32.dll` from them beside the program.
3. Waits for a window owned by the program's process, then for `settle` seconds.
4. Runs a plan made from `--seed` and the app's name: a pointer sweep over a 6 by 4 grid, a left click in each grid cell, a visit to every part of the frame (title bar, each edge and corner), one of each window operation (maximise, minimise, resize, drag an edge, drag the title bar, lose the focus), then `--budget` random steps, then a restore and a close.
5. Closes the window with the keyboard (Alt+F4 on Windows, Cmd+Q on macOS, `WM_DELETE_WINDOW` on X11); a second request follows if the program is still running after 10 seconds.

The random steps are pointer moves (a little beyond the client area too), clicks of all three buttons with up to three clicks, drags, long presses, wheel turns in both directions, keys and key combinations, text in many scripts and with characters outside the Basic Multilingual Plane, input-method compositions, moves to the frame, maximise, minimise, resizes by size and by dragging an edge, a drag of the title bar, and a loss of focus. Clicks, long presses and drags start inside the client area, since just outside it are the title bar's buttons and the close button ends the program. Keys that open file dialogs or end a program (Escape, Ctrl+O, Ctrl+N, Ctrl+S, Ctrl+W, Ctrl+Q) are never random. A window the program opens besides its own is dismissed.

The same seed and budget give the same plan on every OS, so a failure replays: `--app NAME --seed N --budget M`. CI uses the run number as the seed and prints it.

## What fails a run

- The program exits before the plan ends (a demo that stops itself after a fixed time, marked `timed` in `apps.py`, may), or with a non-zero code after the close.
- Its window stops answering a message for `--hang-timeout` seconds (Windows).
- A line on standard error matches an error pattern (`panic`, `assert`, `overflow`, `out of bounds`, `runtime check`, `access violation`, `crash signal`, `fatal`, `exception`, `error`, `invalid`), or a line on standard output matches the stricter set. An app lists lines it is allowed to print in `ignore`; the sound library's complaints about a machine with no sound card are always ignored.
- The window does not close, or no window appears in `--window-timeout` seconds.

A hung window's message says what state the window is in, how much processor time the program used in the next second, and where each thread is (Windows: its instruction pointer and the return addresses into the program found on its stack, with function and line when `llvm-symbolizer` is on `PATH` and the program's `.pdb` is next to it).
- The plan takes longer than `--run-timeout`.

## Drivers

| OS | Input | Windows of the program | Needs |
| --- | --- | --- | --- |
| Windows | `SendInput` (mouse, keys, Unicode text), hit-tests the frame with `WM_NCHITTEST`; input-method messages are posted | `EnumWindows` by process | An interactive desktop session of the user that runs it |
| macOS | `CGEventPost` to the HID tap | `CGWindowListCopyWindowInfo` | Accessibility permission, an unlocked session |
| Linux | XTest on `$DISPLAY` | `_NET_WM_PID` | An X server (`xvfb-run`) |

Each driver is one module that fills in `desktop.Desktop`; `plan.py` and `gui_smoke.py` do not know the OS. Limits: only Windows detects a hung window; a bare Xvfb has no window manager, so maximise and close are sent the way a manager sends them; the input-method steps post the messages without an input method behind them; a DPI change needs a second monitor or a changed setting and is not driven.

## The examples

`apps.py` lists every example that opens a window: `ui-gallery`, `editor`, `imageview`, `music`, `traceview`, `term` (macOS and Linux), `chip8`, `game2d`, `game3d`, `textured-cube`, `webgpu-triangle`, `webgpu-raymarch`, `raymarch-gpu`, `engine-editor` and the engine's games. `scripted_demo` and `showcase` are built by their own `build.jai` and are not driven. `test_gui_smoke.py` fails when a program under `examples/` calls `run_app`, `run_game` or `create_window` and is in neither list. Test programs that open windows (the `Desktop`, `Input`, `Window_Creation`, `Simp` and `Extensions/UI` tests) feed their own events and run under `jacket test`.

`engine-editor` and `engine-particles` are `heavy`: on a runner with only a software GPU a frame takes up to a minute at some window sizes, so they run only with `--heavy` (and on a machine with a GPU).

An app marked `slow` (the engine's games and editor, which draw a frame in seconds on the runner's software GPU) gets a shorter plan with a 3 by 2 grid and a third of the random steps, is never maximised, minimised or made larger than 640 by 480, and gets three times as long to answer and to close. The window of an app that starts a second program and hands over to it (the engine editor, which restarts into a build with its scripts) is followed to the new process.

To add an example, add an `App` to `apps.py` with the arguments that make it open its window and run on its own, and `gpu` or `gl` when it needs a device.

## CI

The `windows-gui` job of `ci.yml` builds `jaic` on `windows-2025`, installs Mesa's OpenGL for the OpenGL examples (the GPU ones use the D3D12 software adapter) and runs the harness over every Windows example that is not heavy, with 40 random steps each. The `linux-gui` job does the same, heavy ones included (lavapipe draws their frames in seconds), on `ubuntu-24.04` under Xvfb, with Mesa's lavapipe as the GPU and the packages `setup-unix` installs for every Linux job (libSDL2 among them, which `game2d`'s gamepad code links). Each is selected by the changes that can affect it, like `windows-smoke`, and uploads each program's logs. Run one by hand with `gh workflow run ci.yml -f jobs=windows-gui` or `-f jobs=linux-gui`.
