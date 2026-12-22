#!/usr/bin/env python3
"""Builds the engine and UI examples with `jacket build` and runs them in a stand-in for the Steam
Deck: Valve's Steam Linux Runtime 4.0 container, on gamescope at 1280x800 with software Vulkan, with
a PulseAudio null sink. Needs Docker, and Linux x86-64 with glibc no newer than the runtime's.

It checks that each program starts and draws a full-screen window that it closes when asked, that
all its libraries are in the runtime, that controller input, resizes, focus changes and SIGTERM
reach a program, that sound comes back after the sound server restarts, and that a machine without a
Vulkan driver is told what to install. Screenshots and logs go to `--work`.

The controller is a virtual one made through SDL inside the program, so what is below SDL (uinput,
evdev, Steam Input) is not exercised.

    python3 tools/deck/run.py --jacket target/debug/jacket --jaic target/debug/jaic [--only NAME]
"""

import argparse
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "gui_smoke"))
sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))

import apps  # noqa: E402
import gui_smoke  # noqa: E402
from repo_output import output_dir  # noqa: E402
from toolkit.repo import ROOT  # noqa: E402

# The engine and UI examples among the windowed programs of tools/gui_smoke.
ENGINE = ["engine-hello", "engine-particles", "engine-nav-demo", "engine-net-minimal", "engine-web-demo", "engine-arena",
          "engine-editor"]
UI = ["ui-gallery", "editor", "imageview", "music", "term", "traceview"]
# Built by its build.jai, with its scripts.
SHOWCASE = apps.App("engine-showcase", "examples/engine/games/showcase/main.jai", cwd="examples/engine/games/showcase",
                    gpu=True)
PROBE = apps.App("probe", "tools/deck/probe/main.jai")

SCREEN = (1280, 800)
SOCKETS = "/tmp/.X11-unix"  # the volume the two containers share: the X and PulseAudio sockets
PULSE = f"unix:{SOCKETS}/pulse"
DEVICE_IMAGE = "jacket-deck-device"
RUNTIME_IMAGE = "jacket-deck-runtime"
DEVICE = "jacket-deck-device-run"
GAME = "jacket-deck-game"


class Failure(Exception):
    pass


def selected_apps():
    return [*(apps.by_name(name) for name in ENGINE), SHOWCASE, *(apps.by_name(name) for name in UI)]


def pristine_image():
    """The runtime as Valve publishes it: what runtime.Dockerfile starts from."""
    for line in (HERE / "runtime.Dockerfile").read_text(encoding="utf-8").splitlines():
        if line.startswith("FROM "):
            return line.split()[1]
    raise Failure("runtime.Dockerfile has no FROM line")


def missing_libraries(report):
    """The lines of `ldd` output that name something the runtime does not have."""
    return [line.strip() for line in report.splitlines() if "not found" in line]


def artifact(folder, app):
    """Where `jacket build` leaves the program of the example in `folder`."""
    if (folder / "jacket.toml").is_file():
        return folder / "target/out/host/debug" / ("showcase" if app.name == SHOWCASE.name else "main")
    return ROOT / "examples/target/out/host/debug/main"


def run(command, timeout=600, check=True, **options):
    result = subprocess.run(command, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout,
                            **options)
    if check and result.returncode != 0:
        output = gui_smoke.tail(result.stdout + result.stderr, 30)
        raise Failure(f"{' '.join(map(str, command))} exited with {result.returncode}:\n{output}")
    return result


def wait_for(what, probe, timeout=180):
    """What `probe` first returns that is true; a failure after `timeout` seconds."""
    deadline = time.monotonic() + timeout
    while True:
        found = probe()
        if found:
            return found
        if time.monotonic() > deadline:
            raise Failure(f"no {what} after {timeout} s")
        time.sleep(0.5)


class Deck:
    def __init__(self, options):
        self.options = options
        self.work = options.work.resolve()
        self.programs = self.work / "programs"
        self.shots = self.work / "screenshots"
        self.logs = self.work / "logs"
        for folder in (self.programs, self.shots, self.logs):
            # A run starts from nothing, so no program or picture is left from another.
            shutil.rmtree(folder, ignore_errors=True)
            folder.mkdir(parents=True, exist_ok=True)

    # Building.

    def images(self):
        for image, file in ((DEVICE_IMAGE, "device.Dockerfile"), (RUNTIME_IMAGE, "runtime.Dockerfile")):
            print(f"building the image {image}", flush=True)
            run(["docker", "build", "-t", image, "-f", str(HERE / file), str(HERE)], timeout=1800)

    def build(self, app):
        print(f"building {app.name}", flush=True)
        source = ROOT / app.source
        folder = source.parent
        command = [str(Path(self.options.jacket).resolve()), "build"]
        if not (folder / "jacket.toml").is_file():
            command.append(source.name)
        run(command, cwd=folder, timeout=self.options.build_timeout)
        program = self.programs / app.name
        shutil.copy2(artifact(folder, app), program)
        return program

    def check_libraries(self, programs):
        names = " ".join(f'"{program}"' for program in programs)
        script = f'for f in {names}; do echo "== $f"; ldd "$f" 2>&1 || exit 1; done'
        report = run(["docker", "run", "--rm", "-v", f"{self.programs}:{self.programs}:ro", pristine_image(), "sh", "-c",
                      script]).stdout
        (self.logs / "libraries.txt").write_text(report, encoding="utf-8")
        missing = missing_libraries(report)
        if missing:
            raise Failure("not in the Steam Linux Runtime 4.0:\n" + "\n".join(missing))

    # The device.

    def mounts(self):
        return ["-v", f"{ROOT}:{ROOT}:ro", "-v", f"{self.work}:{self.work}"]

    def start_device(self):
        self.stop_device()
        session = (f"export XDG_RUNTIME_DIR=/tmp/xdg; mkdir -p -m700 $XDG_RUNTIME_DIR; "
                   f"exec gamescope --backend headless -W {SCREEN[0]} -H {SCREEN[1]} -w {SCREEN[0]} -h {SCREEN[1]} -f -- "
                   f"sleep infinity")
        run(["docker", "run", "-d", "--name", DEVICE, "--network", "none", "--ipc", "shareable", "--shm-size", "1g",
             "-v", f"{DEVICE}:{SOCKETS}", *self.mounts(), DEVICE_IMAGE, "sh", "-c", session])
        wait_for("display from gamescope",
                 lambda: self.device(["xwininfo", "-root"], check=False).returncode == 0, timeout=60)
        self.start_sound()

    def stop_device(self):
        run(["docker", "rm", "-f", GAME, DEVICE], check=False)
        run(["docker", "volume", "rm", "-f", DEVICE], check=False)

    def device(self, command, check=True):
        return run(["docker", "exec", "-e", "DISPLAY=:0", "-e", f"PULSE_SERVER={PULSE}", DEVICE, *command], check=check,
                   timeout=60)

    def start_sound(self):
        run(["docker", "exec", "-d", "-e", "HOME=/tmp", "-e", "XDG_RUNTIME_DIR=/tmp/xdg", DEVICE, "pulseaudio", "-n",
             "--exit-idle-time=-1", "--disallow-exit", "--use-pid-file=no", "--load=module-null-sink sink_name=deck",
             f"--load=module-native-protocol-unix socket={SOCKETS}/pulse auth-anonymous=1"])
        wait_for("sound server", lambda: self.device(["pactl", "info"], check=False).returncode == 0, timeout=60)

    def stop_sound(self):
        self.device(["sh", "-c", 'for p in /proc/[0-9]*; do [ "$(cat $p/comm 2>/dev/null)" = pulseaudio ] '
                                 '&& kill ${p#/proc/}; done; true'])
        wait_for("end of the sound server", lambda: self.device(["pactl", "info"], check=False).returncode != 0, timeout=60)

    def window(self, *command):
        return self.device(["python3", str(HERE / "window.py"), *map(str, command)]).stdout.split()

    # A game.

    def start(self, app, program, image=RUNTIME_IMAGE):
        run(["docker", "rm", "-f", GAME], check=False)
        scratch = self.work / "scratch" / app.name
        scratch.mkdir(parents=True, exist_ok=True)
        extra = gui_smoke.prepare(app, argparse.Namespace(jaic=str(Path(self.options.jaic).resolve()), build_arg=[],
                                                          build_timeout=self.options.build_timeout), self.programs) \
            if app.prepare else []
        arguments = [a.format(work=scratch, repo=ROOT) for a in app.args]
        env = {"DISPLAY": ":0", "GAMESCOPE_WAYLAND_DISPLAY": "gamescope-0", "PULSE_SERVER": PULSE, "HOME": str(scratch),
               **app.env}
        cwd = ROOT / app.cwd if app.cwd else scratch
        run(["docker", "run", "-d", "--init", "--name", GAME, "--network", f"container:{DEVICE}", "--ipc",
             f"container:{DEVICE}", "-v", f"{DEVICE}:{SOCKETS}", *self.mounts(), "-w", str(cwd),
             *(part for key, value in env.items() for part in ("-e", f"{key}={value}")), image, str(program), *extra,
             *arguments])

    def output(self):
        result = run(["docker", "logs", GAME])
        return result.stdout + result.stderr

    def exit_code(self):
        """None while the game runs."""
        state = run(["docker", "inspect", "-f", "{{.State.Running}} {{.State.ExitCode}}", GAME]).stdout.split()
        return None if state[0] == "true" else int(state[1])

    def wait_for_exit(self, timeout=120):
        wait_for("exit of the program", lambda: self.exit_code() is not None, timeout)
        return self.exit_code()

    def alive(self):
        code = self.exit_code()
        if code is not None:
            raise Failure(f"the program exited with {code}")

    def wait_for_window(self):
        def find():
            self.alive()
            found = self.window("find")
            return found and (found[0], int(found[1]), int(found[2]))

        return wait_for("window", find)

    def wait_for_line(self, line):
        def find():
            output = self.output()
            if "probe: FAILED" in output or line not in output and self.exit_code() is not None:
                raise Failure(f"waiting for `{line}`")
            return line in output

        wait_for(f"`{line}`", find)

    def screenshot(self, name, window):
        """Waits until the window shows a picture, not one flat colour, and saves it."""
        path = self.shots / f"{name}.png"

        def drawn():
            self.alive()
            self.device(["import", "-window", window, str(path)])
            colours = self.device(["identify", "-format", "%k", str(path)]).stdout
            return int(colours) > 8

        wait_for("drawn frame", drawn)

    # The checks.

    def smoke(self, app, program):
        self.start(app, program)
        window, width, height = self.wait_for_window()
        if (width, height) != SCREEN:
            raise Failure(f"the window is {width}x{height}, not the screen's {SCREEN[0]}x{SCREEN[1]}")
        self.screenshot(app.name, window)
        self.window("close", window)
        code = self.wait_for_exit()
        if code != 0:
            raise Failure(f"closing the window ended the program with {code}")

    def input_and_window(self, program):
        self.start(PROBE, program)
        window, _, _ = self.wait_for_window()
        self.wait_for_line("probe: controller ok")
        self.window("resize", window, 800, 500)
        self.wait_for_line("probe: view 800x500")
        self.window("focus", "root")
        self.wait_for_line("probe: focus lost")
        self.window("focus", window)
        self.wait_for_line("probe: focus gained")
        # Frames have passed since the controller check, so the picture shows its result.
        self.screenshot(PROBE.name, window)
        run(["docker", "kill", "-s", "TERM", GAME])
        code = self.wait_for_exit()
        if code != 128 + 15:
            raise Failure(f"SIGTERM ended the program with {code}")

    def sound_comes_back(self, program):
        def playing():
            self.alive()
            return self.device(["pactl", "list", "short", "sink-inputs"], check=False).stdout.strip()

        self.start(SHOWCASE, program)
        wait_for("sound from the program", playing)
        self.stop_sound()
        self.start_sound()
        wait_for("sound after the sound server came back", playing)

    def no_vulkan_driver(self, app, program):
        self.start(app, program, image=pristine_image())
        code = self.wait_for_exit()
        if code == 0 or "mesa-vulkan-drivers" not in self.output():
            raise Failure(f"without a Vulkan driver the program exited with {code} and did not say what to install")


def parse(argv):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--jacket", default="target/debug/jacket")
    parser.add_argument("--jaic", default="target/debug/jaic", help="builds the fixtures some examples open with")
    parser.add_argument("--work", type=Path, default=output_dir("deck"))
    parser.add_argument("--only", action="append", help="run one example by name (repeatable); the other checks are skipped")
    parser.add_argument("--build-timeout", type=float, default=900)
    return parser.parse_args(argv)


def main(argv=None):
    options = parse(argv)
    deck = Deck(options)
    chosen = [app for app in selected_apps() if not options.only or app.name in options.only]
    if not chosen:
        raise SystemExit(f"no example is named {', '.join(options.only)}")
    failures = []

    def check(name, action):
        print(f"checking {name}", flush=True)
        try:
            action()
        except (Failure, subprocess.TimeoutExpired) as error:
            failures.append(name)
            print(f"FAILED {name}: {error}", flush=True)
        finally:
            log = run(["docker", "logs", GAME], check=False)
            (deck.logs / f"{name}.log").write_text(log.stdout + log.stderr, encoding="utf-8")
            run(["docker", "rm", "-f", GAME], check=False)

    deck.images()
    programs = {app.name: deck.build(app) for app in chosen}
    if not options.only:
        programs[PROBE.name] = deck.build(PROBE)
    deck.check_libraries(programs.values())
    try:
        deck.start_device()
        for app in chosen:
            check(app.name, lambda app=app: deck.smoke(app, programs[app.name]))
        if not options.only:
            check("controller, resize, focus and SIGTERM", lambda: deck.input_and_window(programs[PROBE.name]))
            check("sound after a restart", lambda: deck.sound_comes_back(programs[SHOWCASE.name]))
            for app in (apps.by_name("ui-gallery"), apps.by_name("engine-hello")):
                check(f"{app.name} without a Vulkan driver", lambda app=app: deck.no_vulkan_driver(app, programs[app.name]))
    finally:
        deck.stop_device()
    print(f"screenshots and logs are in {deck.work}")
    if failures:
        raise SystemExit(f"failed: {', '.join(failures)}")
    print("controller: a virtual SDL device; uinput and Steam Input were not exercised")


if __name__ == "__main__":
    main()
