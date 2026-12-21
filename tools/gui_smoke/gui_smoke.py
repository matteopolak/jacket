#!/usr/bin/env python3
"""Drive every windowed example with real operating-system input and fail on a crash.

    python3 tools/gui_smoke/gui_smoke.py --jaic target/release/jaic [--app NAME ...] [--seed N]

For each app it builds the program, starts it, waits for its window and replays a seeded plan of pointer
moves, clicks, drags, wheel turns, keys, text, resizes and focus changes through the OS's own input
queue (SendInput on Windows, CGEvent on macOS, XTest on X11), then closes the window the way a user does.
A run fails on a crash or a non-zero exit, a window that stops answering, an error on standard error,
a window that will not close, or a program that exits before the plan ends. The same `--seed` replays the
same plan. See docs/maintainers/tools/gui-smoke.md.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
sys.path.insert(1, str(Path(__file__).resolve().parent))

import apps
from plan import make_plan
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

BUILD_MODES = {"default": [], "direct": ["-backend", "direct"], "o2": ["-O2"]}


class Failure(Exception):
    """A run that did not pass: the message says why."""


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

    def note(self, text):
        self.log.append(f"{time.monotonic() - self.started:7.2f}s {text}")

    def build(self):
        self.work.mkdir(parents=True, exist_ok=True)
        exe = self.work / (self.app.name + (".exe" if PLATFORM == "windows" else ""))
        command = [self.args.jaic, str(ROOT / self.app.source), "-exe", str(exe), "-quiet", *BUILD_MODES[self.args.mode], *self.args.build_arg]
        started = time.monotonic()
        result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, timeout=self.args.build_timeout)
        (self.work / "build.log").write_text(result.stdout + result.stderr, encoding="utf-8")
        if result.returncode != 0 or not exe.exists():
            raise Failure(f"build failed ({result.returncode}): " + tail(result.stdout + result.stderr, 12))
        self.built = time.monotonic() - started
        return exe

    def environment(self, exe):
        env = dict(os.environ)
        env.update(self.app.env)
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
        arguments = [a.format(work=self.work, repo=ROOT) for a in self.app.args]
        cwd = ROOT / self.app.cwd if self.app.cwd else self.work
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
            raise Failure(f"exited with {code} {when}\n" + self.output_tail())

    def check_healthy(self, step):
        self.check_alive(f"during {step}")
        windows = self.wait_for_windows(step)
        if self.window not in windows:
            self.window = windows[0]
        # A window that is there on two checks in a row, beside the main one, is a dialog. One seen for the first
        # time may be the program's new window (a restart opens it as the old one closes).
        extras = {w for w in windows if w != self.window}
        for extra in extras & self.extras:
            self.note(f"closing extra window {extra}")
            self.desktop.dismiss(extra)
        self.extras = extras - self.extras
        timeout = self.args.hang_timeout * (3 if self.app.slow else 1)
        if self.window is None or not self.desktop.responsive(self.window, timeout):
            try:
                self.process.wait(timeout=3)  # a window that vanishes with its program ending is no hang
            except subprocess.TimeoutExpired:
                pass
            self.check_alive(f"during {step}")
            raise Failure(f"window did not answer in {timeout:.0f} s (hung) during {step}\n" + symbolize(self.exe, self.desktop.describe(self.window)) + "\n" + self.output_tail())

    def wait_for_windows(self, step):
        """The program's windows; a program may replace its window, so an empty list is given a few seconds."""
        deadline = time.monotonic() + 5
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
        return tail((self.work / "stderr.log").read_text(errors="replace"), 12) or tail((self.work / "stdout.log").read_text(errors="replace"), 8)

    def drive(self):
        if self.app.slow:
            steps = make_plan(f"{self.args.seed}:{self.app.name}", self.args.budget // 3, grid=(3, 2), small=True)
        else:
            steps = make_plan(f"{self.args.seed}:{self.app.name}", self.args.budget)
        self.steps = steps
        deadline = time.monotonic() + self.args.run_timeout * (3 if self.app.slow else 1)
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

    def close(self):
        self.check_healthy("close")
        self.desktop.request_close(self.window)
        for attempt in ("the keyboard", "WM_CLOSE"):
            try:
                self.process.wait(timeout=60 if self.app.slow else 10)
                break
            except subprocess.TimeoutExpired:
                self.note(f"still running after a close from {attempt}")
                self.desktop.force_close(self.window)
        else:
            raise Failure("the program did not exit after its window was closed")
        if self.process.returncode != 0:
            raise Failure(f"exited with {self.process.returncode} after the window closed\n" + self.output_tail())

    def judge_output(self):
        self.out.close()
        self.err.close()
        for name, pattern in (("stderr", STDERR_FAIL), ("stdout", STDOUT_FAIL)):
            for line in (self.work / f"{name}.log").read_text(errors="replace").splitlines():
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
                self.drive()
            except Finished:
                self.note("the program ended by itself")
            self.judge_output()
        except subprocess.TimeoutExpired as error:
            raise Failure(f"timeout: {error}")
        finally:
            if self.process and self.process.poll() is None:
                self.desktop.kill_tree(self.process.pid)
                self.process.kill()
                self.process.wait()
            (self.work / "steps.log").write_text("\n".join(self.log) + "\n", encoding="utf-8")


def symbolize(exe, text):
    """Replace the `APP+0x...` addresses of a thread report with function and line, when llvm-symbolizer is around."""
    addresses = re.findall(r"APP\+(0x[0-9a-f]+)", text)
    tool = shutil.which("llvm-symbolizer")
    if not addresses or not tool:
        return text.replace("APP+", f"{Path(exe).name}+")
    unique = sorted(set(addresses))
    try:
        result = subprocess.run([tool, f"--obj={exe}", "--relative-address", "--functions=short", "--inlining=false", *unique],
                                capture_output=True, text=True, timeout=120)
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
        return round(left + x * width), round(top + y * height)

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
        desktop.move(x, y)
        desktop.button("left", True)
        for i in range(1, 9):
            desktop.move(x + a["dx"] * i // 8, y + a["dy"] * i // 8)
            time.sleep(0.03)
        desktop.button("left", False)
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


PREPARE = {"music_library": music_library, "trace": trace, "chip8_rom": chip8_rom}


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
    parser.add_argument("--heavy", action="store_true", help="also run the apps that take minutes a frame on a software GPU")
    parser.add_argument("--list", action="store_true", help="print the apps and exit")
    parser.add_argument("--json", default=None, help="write the results here")
    return parser.parse_args(argv)


def main(argv=None):
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")  # steps print text in many scripts; a console may not take them
    args = parse_args(argv)
    own = [apps.App(Path(f).stem, str(Path(f).resolve())) for f in args.file]
    selected = [apps.by_name(n) for n in args.app] if args.app else (apps.for_platform(PLATFORM, args.heavy) if not own else [])
    selected += own
    if args.list:
        for app in selected:
            print(app.name, app.source, ",".join(app.platforms), "(heavy)" if app.heavy else "")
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
        if why:
            print("  " + why.replace("\n", "\n  "))
            print("  last steps:\n    " + "\n    ".join(run.log[-8:]))
        results.append({"app": app.name, "status": status, "why": why, "seconds": round(seconds, 1), "seed": args.seed})
    desktop.close()
    if args.json:
        Path(args.json).write_text(json.dumps(results, indent=1), encoding="utf-8")
    return 1 if any(r["status"] == "FAIL" for r in results) else 0


if __name__ == "__main__":
    sys.exit(main())
