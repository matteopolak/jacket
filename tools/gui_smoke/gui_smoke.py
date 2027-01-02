#!/usr/bin/env python3
"""Drive every windowed example with real operating-system input and fail on a crash.

    python3 tools/gui_smoke/gui_smoke.py --jaic target/release/jaic [--app NAME ...] [--seed N]

For each app it builds the program, starts it, waits for its window and sends a seeded sequence of pointer
moves, clicks, drags, wheel turns, keys, text, resizes and focus changes through the OS's own input
queue (SendInput on Windows, CGEvent on macOS, XTest on X11), then closes the window the way a user does.
A run fails on a crash or a non-zero exit, a window that stops answering, an error on standard error,
a window that will not close, or a program that exits before the plan ends. The same `--seed` replays the
same plan.

This script builds each example that opens a window, starts it, and sends it the operating system's own input: pointer moves, clicks, drags, wheel turns, keys, text, resizes, focus changes and a close. A program sees the messages a person would cause (`WM_NCHITTEST`, `WM_SETCURSOR`, `WM_MOUSEMOVE`, `WM_CHAR` on Windows), so code that no test reaches with synthetic events runs.

A program that reports its widgets (`widgets=True` in `apps.py`: `ui-gallery`, `editor`, `engine-editor`) has
each widget visited; see "Widgets" below. The others get a grid of clicks.

```sh
python3 tools/gui_smoke/gui_smoke.py --jaic target/release/jaic                   # every example for this OS
python3 tools/gui_smoke/gui_smoke.py --jaic target/release/jaic --app ui-gallery --seed 12
python3 tools/gui_smoke/gui_smoke.py --jaic target/release/jaic --list
python3 tools/gui_smoke/gui_smoke.py --jaic target/release/jaic --file my_window_program.jai   # any program of your own
```
Run it on a desktop you are not using: it moves the real pointer and types into the window it started. On Linux run it under `xvfb-run -a -s "-screen 0 1280x1024x24 -noreset"`. A run prints `PASS` or `FAIL` for each app, the last steps of a failure and where its logs are (`--work`, default a folder under `$TMPDIR`): `build.log`, `stdout.log`, `stderr.log` and `steps.log`, the plan as it ran.

## What a run does

1. Builds the example with `--jaic` (`--mode direct` and `--mode o2` build with `-backend direct` and `-O2`; `--build-arg` adds any other argument).
2. Starts it with the arguments in `apps.py`, with `--dlls` folders on `PATH` and, for OpenGL examples, `opengl32.dll` from them beside the program.
3. Waits for a window owned by the program's process, then for `settle` seconds.
4. Runs a plan made from `--seed` and the app's name: a pointer sweep over a 6 by 4 grid, a left click in each grid cell, a visit to every part of the frame (title bar, each edge and corner), one of each window operation (maximise, minimise, resize, drag an edge, drag the title bar, lose the focus), then `--budget` random steps, then a restore and a close.
5. Closes the window with the keyboard (Alt+F4 on Windows, Cmd+Q on macOS, `WM_DELETE_WINDOW` on X11); a second request follows if the program is still running after 10 seconds. A program that reports its widgets and asks about unsaved changes first is answered with its `Discard changes` or `Close Without Saving` button.

The random steps are pointer moves (a little beyond the client area too), clicks of all three buttons with up to three clicks, drags, long presses, wheel turns in both directions, keys and key combinations, text in many scripts and with characters outside the Basic Multilingual Plane, input-method compositions, moves to the frame, maximise, minimise, resizes by size and by dragging an edge, a drag of the title bar, and a loss of focus. Clicks, long presses and drags start inside the client area, since just outside it are the title bar's buttons and the close button ends the program. Keys that open file dialogs or end a program (Escape, Ctrl+O, Ctrl+N, Ctrl+S, Ctrl+W, Ctrl+Q) are never random. A window the program opens besides its own is dismissed.

The same seed and budget give the same plan on every OS, so a failure replays: `--app NAME --seed N --budget M`. CI uses the run number as the seed and prints it.

## Widgets

With `JAI_UI_REPORT` set, `Extensions/UI` writes what can be clicked and focused each time it settles (format:
docs/extensions/ui.md). The harness maximises the window, then within the app's action budget (`--actions`
overrides it): clicks each widget it has not clicked, tabs after the rest of a view and controls that close or
delete last, right-clicks those with a context menu, types into text fields, walks the focus with Tab, turns the
wheel of scroll areas, opens menus again for rows not yet used, and sends a random step every fifth action
(`widgets.py`). The frame and window operations of the plan follow. The same seed gives the same actions as long as
the program behaves the same. It prints how many widgets were seen, clicked, focused by keyboard and skipped, with
the reasons, and writes each skipped widget to `coverage.json`. Unvisited widgets do not fail the run; a report
that stops changing does.

A failure names the widget and the seed, and `actions.jsonl` in the app's `--work` folder holds every action.
`--app NAME --replay actions.jsonl` carries them out again, finding each widget by its id.

The program is kept on the machine and in its folder: it gets a home folder under `--work` and a scratch project to
edit, and on Linux stand-ins that only record a call replace the programs that open browsers, file managers and
dialogs, and the terminal's shell runs nothing. `widgets.RULES` lists the widgets never used, with why: the window's
close and minimise buttons, quit, the file manager, and on Windows and macOS the rows that open a native file dialog.
On macOS the stand-ins are not used by programs that call the system directly.

## What fails a run

- The program exits before the plan ends (a demo that stops itself after a fixed time, marked `timed` in `apps.py`, may), or with a non-zero code after the close.
- Its window stops answering a message for `--hang-timeout` seconds (Windows).
- A line on standard error matches an error pattern (`panic`, `assert`, `overflow`, `out of bounds`, `runtime check`, `access violation`, `crash signal`, `fatal`, `exception`, `error`, `invalid`), or a line on standard output matches the stricter set. An app lists lines it is allowed to print in `ignore`; the sound library's complaints about a machine with no sound card are always ignored.
- The window does not close, or no window appears in `--window-timeout` seconds.

A hung window's message says what state the window is in, how much processor time the program used in the next second, and where each thread is (Windows: its instruction pointer and the return addresses into the program found on its stack, with function and line when `llvm-symbolizer` is on `PATH` and the program's `.pdb` is next to it).
A window that will not close also has each thread's calls printed: from `sample` on macOS, and from `gdb` on Linux (`apt-get install gdb`; where the kernel refuses the attach, `sysctl kernel.yama.ptrace_scope=0`).
- The plan takes longer than `--run-timeout`.

## Drivers

| OS | Input | Windows of the program | Needs |
| --- | --- | --- | --- |
| Windows | `SendInput` (mouse, keys, Unicode text), hit-tests the frame with `WM_NCHITTEST`; input-method messages are posted | `EnumWindows` by process | An interactive desktop session of the user that runs it |
| macOS | `CGEventPost` to the HID tap (mouse, keys, Unicode text) | `CGWindowListCopyWindowInfo` | Accessibility permission, an unlocked session |
| Linux | XTest on `$DISPLAY` | `_NET_WM_PID` | An X server (`xvfb-run`) |

Each driver is one module that fills in `desktop.Desktop`; `plan.py` and `gui_smoke.py` do not know the OS. Limits: only Windows detects a hung window; a bare Xvfb has no window manager, so maximise and close are sent the way a manager sends them; the input-method steps post the messages without an input method behind them; a DPI change needs a second monitor or a changed setting and is not driven.

## The examples

`apps.py` lists every example that opens a window: `ui-gallery`, `editor`, `imageview`, `music`, `traceview`, `term` (macOS and Linux), `chip8`, `game2d`, `game3d`, `textured-cube`, `webgpu-triangle`, `webgpu-raymarch`, `raymarch-gpu`, `engine-editor` and the engine's games. `examples/engine/games/scripted_demo` and `showcase` are built by their own `build.jai` and are not driven. `test_gui_smoke.py` fails when a program under `examples/` calls `run_app`, `run_game` or `create_window` and is in neither list. Test programs that open windows (the `Desktop`, `Input`, `Window_Creation`, `Simp` and `Extensions/UI` tests) feed their own events and run under `jacket test`.

The engine's games and editor run on a software GPU in CI, so each frame is queued behind the last. They hold back new frames while two are in flight and configure the surface for a new window size only once the GPU has finished them (`Extensions/WebGPU`'s `Frame_Queue` and `webgpu_surface_step`), so a minimise, a maximise or a large resize leaves the window answering. The window of an app that starts a second program and hands over to it (the engine editor, which restarts into a build with its scripts) is followed to the new process: a window that goes away while the program lives is not a hang if the program opens another that answers.

To add an example, add an `App` to `apps.py` with the arguments that make it open its window and run on its own, and `gpu` or `gl` when it needs a device.

## CI

The `windows-gui` job of `ci.yml` builds `jaic` on `windows-2025`, installs Mesa's OpenGL for the OpenGL examples (the GPU ones use the D3D12 software adapter) and runs the harness over every Windows example with `--budget 40` and the run number as the seed. It first runs `Extensions/Desktop`'s tests, which open real menus and windows. The `linux-gui` job does the same on `ubuntu-24.04` under Xvfb, with Mesa's lavapipe as the GPU and the packages `setup-unix` installs for every Linux job (libSDL2 among them, which `game2d`'s gamepad code links). Each is selected by the changes that can affect it, like `windows-smoke`, and uploads each program's logs. The `macos-gui` job does the same on `macos-15`, on Metal and with no software adapter (the hosted runner lets the process post input). Run one by hand with `gh workflow run ci.yml -f jobs=windows-gui`, `linux-gui` or `macos-gui`.
"""

import argparse
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
sys.path.insert(1, str(Path(__file__).resolve().parent))

import apps
import widgets
from desktop import Failure
from plan import FRAME_SPOTS, WINDOW_TOUR, Step, make_plan
from toolkit.repo import ROOT

PLATFORM = {"win32": "windows", "darwin": "macos"}.get(sys.platform, "linux")

# What on standard error fails a run. A stricter set applies to standard output, where programs print
# their own progress and a word like "error" can be harmless.
STDERR_FAIL = re.compile(
    r"panic|assert|overflow|out of bounds|runtime (check|error)|segmentation|access violation|fatal|crash signal|"
    r"unhandled|exception|abort|\berror\b|invalid",
    re.IGNORECASE,
)
STDOUT_FAIL = re.compile(r"panic|assertion|overflow|out of bounds|runtime (check|error)|crash signal|access violation", re.IGNORECASE)

# Lines no program is at fault for: the sound library reporting that the machine has no sound card.
HOST_NOISE = (r"^ALSA lib ",)

# This many actions in a row that leave the widget report as it was mean the program no longer writes it.
STALE_LIMIT = 5
PLACE_SLACK = 4  # pixels the window may be off its place, which rounding explains

BUILD_MODES = {"default": [], "direct": ["-backend", "direct"], "o2": ["-O2"]}


class Finished(Exception):
    """A timed program ended by itself with status 0 before the plan did."""


def load_driver():
    if PLATFORM == "windows":
        import win32
        win32.prepare_process()
        return win32.Win32Desktop()
    if PLATFORM == "macos":
        import macos
        return macos.MacDesktop()
    import x11
    return x11.X11Desktop()


class Run:
    """One app: build it, start it, drive it, close it."""

    def __init__(self, app, args, desktop, work):
        self.app = app
        self.args = args
        self.desktop = desktop
        self.work = work / app.name
        self.log = []
        self.process = None
        self.window = None
        self.extras = set()
        self.report_path = self.work / "widgets.json"
        self.report = None
        self.explorer = None
        self.stale = 0  # actions in a row that left the report as it was
        self.changed = 0.0  # when the report last showed more input than before
        self.report_wait = 1.5  # seconds to wait for an action to show in the report
        self.resize_wait = 0.5  # seconds for a resized window to lay out again
        self.place = None  # the window's content on the screen as the exploration starts: left, top, width, height

    def note(self, text):
        self.log.append(f"{time.monotonic() - self.started:7.2f}s {text}")

    def build(self):
        self.work.mkdir(parents=True, exist_ok=True)
        exe = self.work / (self.app.name + (".exe" if PLATFORM == "windows" else ""))
        command = [self.args.jaic, str(ROOT / self.app.source), "-exe", str(exe), "-quiet", *BUILD_MODES[self.args.mode], *self.args.build_arg]
        started = time.monotonic()
        result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=self.args.build_timeout)
        (self.work / "build.log").write_text(result.stdout + result.stderr, encoding="utf-8")
        if result.returncode != 0 or not exe.exists():
            raise Failure(f"build failed ({result.returncode}): " + tail(result.stdout + result.stderr, 12))
        self.built = time.monotonic() - started
        return exe

    def environment(self, exe):
        env = dict(os.environ)
        env.update({key: value.format(work=self.work, repo=ROOT) for key, value in self.app.env.items()})
        if self.app.widgets:
            env.update(sandbox(self.work, env.get("PATH", ""), PLATFORM))
            env["JAI_UI_REPORT"] = str(self.report_path)
        if PLATFORM == "linux" and not env.get("XDG_RUNTIME_DIR"):
            runtime = self.work / "runtime"
            runtime.mkdir(mode=0o700, exist_ok=True)
            env["XDG_RUNTIME_DIR"] = str(runtime)
        folders = [str(Path(d).resolve()) for d in self.args.dlls]
        env["PATH"] = os.pathsep.join(folders + [env.get("PATH", "")])
        if self.app.gl:
            for folder in self.args.dlls:
                for dll in Path(folder).glob("opengl32.dll"):
                    shutil.copy(dll, exe.parent)
            env.setdefault("GALLIUM_DRIVER", "llvmpipe")
        return env

    def start(self, exe):
        extra = prepare(self.app, self.args, self.work)
        arguments = [a.format(work=self.work, repo=ROOT) for a in apps.arguments(self.app, PLATFORM)]
        cwd = ROOT / self.app.cwd if self.app.cwd else self.work
        self.report_path.unlink(missing_ok=True)
        self.out = open(self.work / "stdout.log", "wb")
        self.err = open(self.work / "stderr.log", "wb")
        flags = subprocess.CREATE_NEW_PROCESS_GROUP if PLATFORM == "windows" else 0
        self.process = subprocess.Popen([str(exe), *extra, *arguments], cwd=cwd, env=self.environment(exe),
                                        stdout=self.out, stderr=self.err, stdin=subprocess.DEVNULL, creationflags=flags)
        self.note(f"started pid {self.process.pid}")

    def wait_for_window(self):
        deadline = time.monotonic() + self.app.settle + self.args.window_timeout
        while time.monotonic() < deadline:
            self.check_alive("before its window appeared")
            found = self.desktop.windows_of(self.process.pid)
            if found:
                self.window = found[0]
                time.sleep(self.app.settle if self.args.settle is None else self.args.settle)
                self.check_alive("while it settled")
                self.note("window up")
                return
            time.sleep(0.25)
        raise Failure(f"no window after {self.args.window_timeout:.0f} s")

    def check_alive(self, when):
        code = self.process.poll()
        if code == 0 and self.app.timed and self.window is not None:
            raise Finished
        if code is not None:
            raise Failure(f"exited with {code} {when}\n" + self.output_tail() + self.signal_report(code))

    def signal_report(self, code):
        """What the system says of a program that a signal ended, to add to its failure."""
        if code >= 0:
            return ""
        report = self.desktop.crash_report(self.process.pid, self.work)
        return "\n" + report if report else ""

    def check_healthy(self, step):
        self.check_alive(f"during {step}")
        if hasattr(self.desktop, "where"):
            self.note("where: " + self.desktop.where(self.window))
        windows = self.wait_for_windows(step)
        if self.window not in windows:
            self.window = windows[0]
        # A window that is there on two checks in a row, beside the main one, is a dialog. One seen for the first
        # time may be the program's new window (a restart opens it as the old one closes).
        # A window the program reports is its own (a pane dragged out); any other is a dialog.
        own = set(self.report.size) if self.report else set()
        extras = {w for w in windows if w != self.window and self.desktop.report_handle(w) not in own}
        for extra in extras & self.extras:
            self.note(f"closing extra window {extra}")
            self.desktop.dismiss(extra)
        self.extras = extras - self.extras
        timeout = self.args.hang_timeout
        if self.window is None or not self.desktop.responsive(self.window, timeout):
            if self.follow_new_window(step, timeout):
                return
            try:
                self.process.wait(timeout=3)  # a window that vanishes with its program ending is no hang
            except subprocess.TimeoutExpired:
                pass
            self.check_alive(f"during {step}")
            raise Failure(f"window did not answer in {timeout:.0f} s (hung) during {step}\n" + symbolize(self.exe, self.desktop.describe(self.window)) + "\n" + self.output_tail())

    def follow_new_window(self, step, timeout):
        """Whether the window that stopped answering was replaced by a new one that answers. A program that restarts
        into another build (the engine editor) destroys its window and opens another: that is not a hang. A window
        that is still listed and does not answer is, and so is a program that opens no new window in `timeout`."""
        deadline = time.monotonic() + timeout
        while True:
            windows = self.desktop.windows_of(self.process.pid)
            if self.window in windows:
                return False
            if windows:
                self.note(f"window {self.window} was replaced by {windows[0]}")
                self.window = windows[0]
                return self.desktop.responsive(self.window, max(deadline - time.monotonic(), 1))
            if time.monotonic() > deadline:
                raise Failure(f"the window disappeared while the program kept running, during {step}\n" + self.output_tail())
            self.check_alive(f"during {step}")
            time.sleep(0.05)

    def wait_for_windows(self, step):
        """The program's windows; a program may replace its window, so an empty list is given the hang timeout,
        like a window that stopped answering (`follow_new_window`)."""
        deadline = time.monotonic() + self.args.hang_timeout
        windows = self.desktop.windows_of(self.process.pid)
        while not windows and time.monotonic() < deadline:
            self.check_alive(f"during {step}")
            time.sleep(0.25)
            windows = self.desktop.windows_of(self.process.pid)
        if not windows:
            raise Failure(f"the window disappeared while the program kept running, during {step}\n" + self.output_tail())
        return windows

    def output_tail(self):
        self.out.flush()
        self.err.flush()
        return tail((self.work / "stderr.log").read_text(encoding="utf-8", errors="replace"), 12) or tail((self.work / "stdout.log").read_text(encoding="utf-8", errors="replace"), 8)

    def drive(self):
        steps = make_plan(f"{self.args.seed}:{self.app.name}", self.args.budget)
        self.steps = steps
        deadline = time.monotonic() + self.args.run_timeout
        for index, step in enumerate(steps):
            if time.monotonic() > deadline:
                raise Failure(f"the plan did not finish in {self.args.run_timeout} s (stopped at step {index} of {len(steps)})")
            self.note(f"step {index}: {step}")
            if step.kind == "close":
                self.close()
                return
            try:
                perform(self.desktop, self.window, step)
            except (OSError, ValueError, AttributeError) as error:
                # The window can vanish under a step; if the program is fine, the driver is what broke.
                self.check_healthy(str(step))
                raise Failure(f"the input driver failed during {step}: {error!r}")
            time.sleep(self.args.pace)
            self.check_healthy(str(step))

    def read_report(self, after=None, timeout=None):
        """The program's latest widget report, once it holds still. With `after`, one that has applied more input than
        that. An action that sends the program nothing new (the pointer already there) leaves the report as it was, and a
        program that repaints without end never holds still: after `timeout` seconds the latest report is the answer."""
        deadline = time.monotonic() + (timeout or self.report_wait)
        previous = None
        while True:
            try:
                text = self.report_path.read_text(encoding="utf-8")
            except (OSError, UnicodeDecodeError):
                text = ""
            late = time.monotonic() > deadline
            if text and (late or text == previous):
                report = widgets.parse_report(text)
                self.desktop.content_sizes(report.size)
                # A count that went down is a new process: the program restarted.
                if late or after is None or report.events != after:
                    if after is None or report.events != after:
                        self.stale, self.changed = 0, time.monotonic()
                    else:
                        self.stale += 1
                    if self.stale >= STALE_LIMIT and time.monotonic() - self.changed >= self.args.hang_timeout:
                        raise Failure(f"the widget report has not changed over the last {self.stale} actions: the program "
                                      f"stopped writing it, or takes no input{self.open_dialogs()}\n" + symbolize(self.exe, self.desktop.describe(self.window))
                                      + "\n" + self.output_tail())
                    return report
            elif late:
                raise Failure("no widget report: the program does not use Extensions/UI's run_app, or drew no frame\n" + self.output_tail())
            previous = text
            self.check_alive("while waiting for its widget report")
            time.sleep(0.05)

    def open_dialogs(self):
        """What to add to a failure when the program has windows its report does not name: they are dialogs."""
        own = set(self.report.size) if self.report else set()
        dialogs = [w for w in self.desktop.windows_of(self.process.pid)
                   if w != self.window and self.desktop.report_handle(w) not in own]
        return f"; a dialog is open (window {', '.join(map(str, dialogs))})" if dialogs else ""

    def screen_point(self, widget):
        windows = self.desktop.windows_of(self.process.pid)
        window = next((w for w in windows if self.desktop.report_handle(w) == widget.window), self.window)
        left, top, _, _ = self.desktop.client_rect(window)
        self.desktop.focus(window)
        return left + widget.point[0], top + widget.point[1]

    def act(self, action):
        """Carry out one `widgets.Action`."""
        desktop = self.desktop
        windows = self.wait_for_windows(action)
        if self.window not in windows:  # a program that restarts opens a new window
            self.window = windows[0]
        widget = None
        if action.widget:
            widget = next((w for w in self.report.widgets if w.id == action.widget), None)
            if widget is None:
                raise Failure(f"the widget `{action.widget}` is not there: the program took another course than before")
        if action.kind in ("click", "context", "scroll", "type"):
            if not widget.visible:
                raise Failure(f"the widget `{action.widget}` is {widget.state}: the program took another course than before")
            desktop.move(*self.screen_point(widget))
            time.sleep(0.03)
        if action.kind in ("click", "context"):
            self.tap("right" if action.kind == "context" else "left")
        elif action.kind == "scroll":
            desktop.wheel(0, action.args["dy"])
        elif action.kind == "type":
            if self.report.focus != widget.id:
                self.tap("left")
                time.sleep(0.05)
            desktop.text(action.args["text"])
            if action.args["enter"]:
                perform(desktop, self.window, Step("key", {"name": "enter"}))
        elif action.kind == "tab":
            perform(desktop, self.window, Step("key", {"name": "tab"}))
        elif action.kind == "escape":
            perform(desktop, self.window, Step("key", {"name": "escape"}))
        elif action.kind == "unfocus":
            empty = self.empty_point()
            if empty:
                perform(desktop, self.window, Step("click", {"x": empty[0], "y": empty[1], "button": "left", "count": 1}))
        elif action.kind == "random":
            perform(desktop, self.window, widgets.random_plan_step(action))

    def tap(self, button):
        """Click `button` where the pointer is. False when the driver kept the press back."""
        sent = self.desktop.button(button, True) is not False
        time.sleep(0.02)
        self.desktop.button(button, False)
        return sent

    def empty_point(self):
        """A place in the main window, as fractions, that no widget covers."""
        handle, (width, height) = next(iter(self.report.size.items()))
        rects = [w.rect for w in self.report.widgets if w.window == handle and w.visible and "scroll" not in w.flags]
        for fy in (0.98, 0.5, 0.02, 0.75, 0.25):
            for fx in (0.98, 0.02, 0.5, 0.75, 0.25):
                x, y = fx * width, fy * height
                if not any(r[0] <= x < r[0] + r[2] and r[1] <= y < r[1] + r[3] for r in rects):
                    return fx, fy
        return None

    def explore(self):
        """Visit the program's widgets (or replay a recorded run) with the window as large as the screen, so that most
        are on show, then tour the window's frame: the tour leaves it small."""
        self.report = self.read_report(timeout=self.args.window_timeout)
        self.run_step("maximize", lambda: perform(self.desktop, self.window, Step("maximize")))
        time.sleep(self.resize_wait)
        # A first frame may take long to draw: wait for the program to show that it took input since the resize.
        self.place = left, top, width, height = self.desktop.client_rect(self.window)
        before = self.read_report()
        self.desktop.move(left + width // 2, top + height // 2)
        self.report = self.read_report(after=before.events, timeout=self.args.window_timeout)
        replay = None
        if self.args.replay:
            lines = Path(self.args.replay).read_text(encoding="utf-8").splitlines()
            replay = [widgets.Action.from_record(json.loads(line)) for line in lines if line]
        self.explorer = widgets.Explorer(f"{self.args.seed}:{self.app.name}", self.args.actions or self.app.actions, PLATFORM)
        # A second for each action of the budget, and no less than a plan gets.
        limit = max(self.args.run_timeout, self.explorer.budget)
        deadline = time.monotonic() + limit
        events = None
        with open(self.work / "actions.jsonl", "w", encoding="utf-8") as record:
            index = 0
            while time.monotonic() < deadline:
                self.report = self.read_report(after=events)
                if self.put_back():
                    self.report = self.read_report()
                if replay is None:
                    action = self.explorer.next(self.report)
                else:
                    action = replay[index] if index < len(replay) else None
                if action is None:
                    break
                events = self.report.events
                record.write(json.dumps(action.record(), ensure_ascii=False) + "\n")
                record.flush()
                self.note(f"action {index}: {action}")
                self.current_action = action
                self.run_step(action, lambda: self.act(action))
                index += 1
            else:
                self.explorer.ran_out_of_time()
                raise Failure(f"the exploration did not finish in {limit:.0f} s")
        for step in [Step("frame_move", {"spot": name}) for name in FRAME_SPOTS] + WINDOW_TOUR + [Step("restore")]:
            self.current_action = widgets.Action("window", args={"step": str(step)})
            self.run_step(step, lambda: perform(self.desktop, self.window, step))

    def put_back(self):
        """Put the window back when a drag of its title bar has moved it past the place it had: the widgets out there
        are off the screen or under the Dock or the taskbar, which would take their clicks. Whether it did."""
        left, top, width, height = self.desktop.client_rect(self.window)
        first_left, first_top, first_width, first_height = self.place
        moved = max(abs(left - first_left), abs(top - first_top)) > PLACE_SLACK
        inside = (left >= first_left and top >= first_top and left + width <= first_left + first_width
                  and top + height <= first_top + first_height)
        if inside or not moved:
            return False
        self.note(f"the window went to {left},{top} {width}x{height}: putting it back")
        self.run_step("putting the window back", lambda: self.desktop.shift(self.window, first_left - left, first_top - top))
        time.sleep(self.resize_wait)
        return True

    def run_step(self, what, do):
        try:
            do()
        except (OSError, ValueError, AttributeError) as error:
            # The window can vanish under a step; if the program is fine, the driver is what broke.
            self.check_healthy(str(what))
            raise Failure(f"the input driver failed during {what}: {error!r}")
        time.sleep(self.args.pace)
        self.check_healthy(str(what))

    def finding(self):
        """Where a failed exploration was, and how to run it again."""
        action = getattr(self, "current_action", None)
        if not self.explorer or not action:
            return ""
        replay = self.work / "actions.jsonl"
        again = [sys.executable, "tools/gui_smoke/gui_smoke.py", "--jaic", self.args.jaic, "--app", self.app.name,
                 "--seed", str(self.args.seed), "--replay", str(replay)]
        return (f"\nwidget: {action.widget or '(none)'}\nafter {len(self.explorer.taken)} actions, seed {self.args.seed}; "
                f"the sequence is in {replay}\nreplay: {shlex.join(again)}")

    def close(self):
        self.check_healthy("close")
        self.desktop.request_close(self.window)
        stuck = ""
        for attempt in ("the keyboard", "WM_CLOSE"):
            try:
                self.wait_for_exit(10)
                break
            except subprocess.TimeoutExpired:
                self.note(f"still running after a close from {attempt}")
                # What it was doing says whether it is stuck or never saw the request.
                stuck = stuck or "\nstill running 10 s after the first request to close:\n" + symbolize(self.exe, self.desktop.describe(self.window))
                self.desktop.force_close(self.window)
        else:
            raise Failure("the program did not exit after its window was closed" + stuck)
        if self.process.returncode != 0:
            code = self.process.returncode
            raise Failure(f"exited with {code} after the window closed\n" + self.output_tail() + stuck + self.signal_report(code))

    def wait_for_exit(self, seconds):
        """Wait for the program to end, answering once if it asks about unsaved changes first."""
        deadline = time.monotonic() + seconds
        answered = not self.app.widgets
        while True:
            try:
                self.process.wait(timeout=max(min(deadline - time.monotonic(), 0.2), 0))
                return
            except subprocess.TimeoutExpired:
                if time.monotonic() >= deadline:
                    raise
            answered = answered or self.discard_unsaved()

    def discard_unsaved(self):
        """Press the button that discards unsaved changes, when the latest widget report shows one."""
        try:
            report = widgets.parse_report(self.report_path.read_text(encoding="utf-8"))
            button = next((w for w in report.widgets
                           if w.kind == "BUTTON" and w.label in widgets.DISCARD_LABELS and w.visible), None)
            if button is None:
                return False
            self.note("the program asks about unsaved changes: discarding them")
            # The window may have been resized since the last action's report.
            self.desktop.content_sizes(report.size)
            self.desktop.move(*self.screen_point(button))
            time.sleep(0.03)
            if not self.tap("left"):
                # The press did not go out, so the question is still unanswered.
                return False
        except (OSError, UnicodeDecodeError, ValueError, widgets.ReportError):
            # The program is writing the report, or its window went as it exited.
            return False
        return True

    def judge_output(self):
        self.out.close()
        self.err.close()
        for name, pattern in (("stderr", STDERR_FAIL), ("stdout", STDOUT_FAIL)):
            for line in (self.work / f"{name}.log").read_text(encoding="utf-8", errors="replace").splitlines():
                if pattern.search(line) and not any(re.search(p, line) for p in (*HOST_NOISE, *self.app.ignore)):
                    raise Failure(f"{name}: {line.strip()[:300]}")

    def run(self):
        self.started = time.monotonic()
        try:
            exe = self.exe = self.build()
            self.started = time.monotonic()
            self.start(exe)
            self.wait_for_window()
            try:
                if self.app.widgets:
                    self.explore()
                    self.close()
                else:
                    self.drive()
            except Finished:
                self.note("the program ended by itself")
            self.judge_output()
        except subprocess.TimeoutExpired as error:
            raise Failure(f"timeout: {error}" + self.finding())
        except (OSError, subprocess.SubprocessError) as error:
            raise Failure(f"{type(error).__name__}: {error}" + self.finding())
        except widgets.ReportError as error:
            raise Failure(str(error) + self.finding())
        except Failure as failure:
            raise Failure(str(failure) + self.finding())
        finally:
            if self.process and self.process.poll() is None:
                self.desktop.kill_tree(self.process.pid)
                self.process.kill()
                self.process.wait()
            (self.work / "steps.log").write_text("\n".join(self.log) + "\n", encoding="utf-8")


# Programs that would leave the program or the machine: each is replaced by one that only records the call.
STAND_INS = ("xdg-open", "gio", "gnome-open", "kde-open", "sensible-browser", "x-www-browser", "firefox", "chromium",
             "google-chrome", "zenity", "kdialog", "nautilus", "dolphin", "thunar")


def sandbox(work, path, platform):
    """Environment that keeps a driven program inside `work`: its home, and on Linux stand-ins for the programs that
    open things and a shell for its terminal that runs nothing."""
    home = work / "home"
    for folder in (home, home / "config", home / "data", home / "cache", work / "stand-ins"):
        folder.mkdir(parents=True, exist_ok=True)
    env = {"HOME": str(home), "USERPROFILE": str(home), "XDG_CONFIG_HOME": str(home / "config"),
           "XDG_DATA_HOME": str(home / "data"), "XDG_CACHE_HOME": str(home / "cache")}
    if platform == "windows":
        # Lines typed into a terminal reach `findstr`, which prints them and runs none.
        env["COMSPEC"] = str(Path(os.environ.get("SystemRoot", r"C:\Windows")) / "System32" / "findstr.exe")
        return env
    log = shlex.quote(str(work / "blocked.log"))
    for name in STAND_INS:
        write_script(work / "stand-ins" / name, f'echo "{name} $*" >> {log}\nexit 1\n')
    shell = work / "stand-ins" / "shell"
    write_script(shell, f'echo "no shell here"\nwhile IFS= read -r line; do echo "typed: $line" >> {log}; echo "typed: $line"; done\n')
    env["SHELL"] = str(shell)
    env["PATH"] = os.pathsep.join([str(work / "stand-ins"), path])
    return env


def write_script(path, body):
    path.write_text("#!/bin/sh\n" + body, encoding="utf-8")
    path.chmod(0o755)


def symbolize(exe, text):
    """Replace the `APP+0x...` addresses of a thread report with function and line, when llvm-symbolizer is around."""
    addresses = re.findall(r"APP\+(0x[0-9a-f]+)", text)
    tool = shutil.which("llvm-symbolizer")
    if not addresses or not tool:
        return text.replace("APP+", f"{Path(exe).name}+")
    unique = sorted(set(addresses))
    try:
        result = subprocess.run([tool, f"--obj={exe}", "--relative-address", "--functions=short", "--inlining=false", *unique],
                                capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=120)
    except (OSError, subprocess.SubprocessError):
        return text.replace("APP+", f"{Path(exe).name}+")
    groups = [group.strip().replace("\n", " at ") for group in result.stdout.strip().split("\n\n")]
    if len(groups) != len(unique):
        return text.replace("APP+", f"{Path(exe).name}+")
    names = dict(zip(unique, groups))
    return re.sub(r"APP\+(0x[0-9a-f]+)", lambda m: f"{m.group(1)} [{names[m.group(1)]}]", text)


def perform(desktop, window, step):
    """Run one step of the plan against `window`."""
    kind, a = step.kind, step.args

    def point(x, y):
        left, top, width, height = desktop.client_rect(window)
        return desktop.clear_of_buttons(window, round(left + x * width), round(top + y * height))

    def go(x, y):
        desktop.move(*point(x, y))

    def press(name, modifiers=""):
        held = [m for m in modifiers.split("+") if m]
        for m in held:
            desktop.key(m, True)
        desktop.key(name, True)
        time.sleep(0.02)
        desktop.key(name, False)
        for m in reversed(held):
            desktop.key(m, False)

    if kind not in ("minimize", "focus_loss"):
        desktop.focus(window)
    if kind == "settle":
        time.sleep(0.5)
    elif kind == "move":
        go(a["x"], a["y"])
    elif kind == "click":
        go(a["x"], a["y"])
        for _ in range(a["count"]):
            desktop.button(a["button"], True)
            time.sleep(0.02)
            desktop.button(a["button"], False)
            time.sleep(0.04)
    elif kind == "hold":
        go(a["x"], a["y"])
        desktop.button(a["button"], True)
        time.sleep(a["ms"] / 1000)
        desktop.button(a["button"], False)
    elif kind == "drag":
        go(a["x"], a["y"])
        desktop.button(a["button"], True)
        for i in range(1, 9):
            go(a["x"] + (a["x2"] - a["x"]) * i / 8, a["y"] + (a["y2"] - a["y"]) * i / 8)
            time.sleep(0.015)
        desktop.button(a["button"], False)
    elif kind == "wheel":
        go(a["x"], a["y"])
        desktop.wheel(a["dx"], a["dy"])
    elif kind == "key":
        press(a["name"], a.get("modifiers", ""))
    elif kind == "text":
        desktop.text(a["text"])
    elif kind == "compose":
        desktop.compose(window, a["composing"], a["result"])
    elif kind == "frame_move":
        desktop.move(*desktop.frame_point(window, a["spot"]))
    elif kind == "maximize":
        desktop.maximize(window)
        time.sleep(0.5)
        desktop.restore(window)
    elif kind == "minimize":
        desktop.minimize(window)
        time.sleep(0.4)
        desktop.restore(window)
    elif kind == "restore":
        desktop.restore(window)
    elif kind == "resize":
        desktop.resize(window, a["width"], a["height"])
    elif kind in ("drag_resize", "title_drag"):
        x, y = desktop.frame_point(window, a.get("spot", "title"))
        desktop.drag((x, y), (x + a["dx"], y + a["dy"]))
    elif kind == "focus_loss":
        desktop.lose_focus(window)
    elif kind == "idle":
        time.sleep(a["ms"] / 1000)
    else:
        raise ValueError(f"unknown step {kind}")


def prepare(app, args, work):
    """Build the fixtures `app.prepare` names; returns arguments to put before the app's own."""
    if not app.prepare:
        return []
    return PREPARE[app.prepare](app, args, work)


def build_tool(args, source, out):
    exe = out.with_suffix(".exe") if PLATFORM == "windows" else out
    subprocess.run([args.jaic, str(ROOT / source), "-exe", str(exe), "-quiet", *args.build_arg], check=True, cwd=ROOT, timeout=args.build_timeout)
    return exe


def music_library(app, args, work):
    folder = work / "library"
    tool = work / ("music.exe" if PLATFORM == "windows" else "music")
    subprocess.run([str(tool), str(folder), "--generate"], check=True, cwd=work, timeout=60)
    return [str(folder)]


def trace(app, args, work):
    recorder = build_tool(args, "examples/traceview/tools/record/main.jai", work / "record")
    path = work / "work.jipt"
    subprocess.run([str(recorder), str(path)], check=True, cwd=work, timeout=60, capture_output=True)
    return [str(path)]


def chip8_rom(app, args, work):
    assembler = build_tool(args, "examples/chip8/tools/asm/main.jai", work / "asm")
    rom = work / "paddle.ch8"
    subprocess.run([str(assembler), str(ROOT / "examples/chip8/programs/paddle.asm"), str(rom)], check=True, cwd=work, timeout=60)
    return [str(rom)]


def editor_project(app, args, work):
    """A folder for the editor to work in: what it saves, renames or deletes stays here."""
    folder = work / "project"
    shutil.rmtree(folder, ignore_errors=True)
    (folder / "src").mkdir(parents=True)
    (folder / "README.md").write_text("# Scratch project\n", encoding="utf-8")
    (folder / "src" / "main.jai").write_text('#import "Basic";\n\nmain :: () {\n    print("hello\\n");\n}\n', encoding="utf-8")
    (folder / "src" / "notes.txt").write_text("one\ntwo\nthree\n", encoding="utf-8")
    return [str(folder)]


def engine_project(app, args, work):
    """A copy of the showcase game's assets, without its scripts (building them would restart the editor) or its
    scene, which needs them: the editor opens its demo scene."""
    folder = work / "project"
    shutil.rmtree(folder, ignore_errors=True)
    shutil.copytree(ROOT / "examples/engine/games/showcase/assets", folder / "assets", ignore=shutil.ignore_patterns("*.scene.json"))
    return ["--project", str(folder)]


PREPARE = {"music_library": music_library, "trace": trace, "chip8_rom": chip8_rom, "editor_project": editor_project,
           "engine_project": engine_project}


def tail(text, lines):
    return "\n".join(text.strip().splitlines()[-lines:])


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--jaic", required=True, help="the compiler")
    parser.add_argument("--app", action="append", default=[], help="an app to run (default: all for this OS)")
    parser.add_argument("--seed", type=int, default=1, help="plan seed; a failure replays with the same one")
    parser.add_argument("--budget", type=int, default=60, help="random steps per app, after the fixed sweep")
    parser.add_argument("--file", action="append", default=[], help="a program of your own (a .jai file) to drive like an app")
    parser.add_argument("--mode", choices=sorted(BUILD_MODES), default="default", help="how the apps are built")
    parser.add_argument("--build-arg", action="append", default=[], help="an extra argument for jaic")
    parser.add_argument("--dlls", action="append", default=[], help="a folder of DLLs the programs need (on PATH; opengl32.dll is copied beside OpenGL apps)")
    parser.add_argument("--work", default=None, help="scratch folder (default: a new one under target/)")
    parser.add_argument("--pace", type=float, default=0.05, help="seconds between steps")
    parser.add_argument("--settle", type=float, default=None, help="seconds to wait once a window is up")
    parser.add_argument("--window-timeout", type=float, default=90)
    parser.add_argument("--hang-timeout", type=float, default=20)
    parser.add_argument("--build-timeout", type=float, default=900)
    parser.add_argument("--run-timeout", type=float, default=240, help="seconds for one app's plan")
    parser.add_argument("--actions", type=int, default=0, help="widget actions per app that reports its widgets (default: the app's own)")
    parser.add_argument("--replay", default=None, help="an actions.jsonl of a failed run, to carry out again (with --app)")
    parser.add_argument("--list", action="store_true", help="print the apps and exit")
    parser.add_argument("--json", default=None, help="write the results here")
    return parser.parse_args(argv)


def main(argv=None):
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")  # steps print text in many scripts; a console may not take them
    args = parse_args(argv)
    own = [apps.App(Path(f).stem, str(Path(f).resolve())) for f in args.file]
    selected = [apps.by_name(n) for n in args.app] if args.app else (apps.for_platform(PLATFORM) if not own else [])
    selected += own
    if args.list:
        for app in selected:
            print(app.name, app.source, ",".join(app.platforms))
        return 0
    work = Path(args.work) if args.work else Path(os.environ.get("TMPDIR", "/tmp")) / f"gui_smoke_{os.getpid()}"
    work.mkdir(parents=True, exist_ok=True)
    desktop = load_driver()
    results = []
    for app in selected:
        if PLATFORM not in app.platforms:
            print(f"SKIP {app.name}: {app.reason}")
            continue
        run = Run(app, args, desktop, work)
        started = time.monotonic()
        try:
            run.run()
            status, why = "PASS", ""
        except Failure as failure:
            status, why = "FAIL", str(failure)
        except (OSError, subprocess.SubprocessError) as error:
            status, why = "FAIL", f"{type(error).__name__}: {error}"
        seconds = time.monotonic() - started
        print(f"{status} {app.name} ({seconds:.0f} s, seed {args.seed}, mode {args.mode})")
        coverage = None
        if run.explorer and not args.replay:
            coverage = run.explorer.coverage()
            print("  " + run.explorer.summary().replace("\n", "\n  "))
            (run.work / "coverage.json").write_text(json.dumps({**coverage, "widgets": run.explorer.skipped()}, indent=1), encoding="utf-8")
        if why:
            print("  " + why.replace("\n", "\n  "))
            print("  last steps:\n    " + "\n    ".join(run.log[-8:]))
        results.append({"app": app.name, "status": status, "why": why, "seconds": round(seconds, 1), "seed": args.seed, "coverage": coverage})
    desktop.close()
    if args.json:
        Path(args.json).write_text(json.dumps(results, indent=1), encoding="utf-8")
    return 1 if any(r["status"] == "FAIL" for r in results) else 0


if __name__ == "__main__":
    sys.exit(main())
