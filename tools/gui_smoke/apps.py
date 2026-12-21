"""The programs the harness drives: every example and demo that opens a window.

An `App` names a source file, the arguments that make it open its window and start (a folder of
images, a ROM), and what each OS needs. `inventory()` is the list the docs print; the unit test checks
it against `examples/`, so a new windowed example fails the test until it is listed here or in `NOT_DRIVEN`.
"""

from dataclasses import dataclass, field
from pathlib import Path

ALL_OS = ("windows", "macos", "linux")


@dataclass
class App:
    name: str
    source: str  # relative to the repository
    args: list = field(default_factory=list)  # may name `{work}` (scratch folder) and `{repo}`
    env: dict = field(default_factory=dict)
    cwd: str = ""  # relative to the repository; empty runs in the scratch folder
    prepare: str = ""  # a function of `Prepare` below that builds fixtures and returns extra arguments
    platforms: tuple = ALL_OS
    gpu: bool = False  # needs a WebGPU adapter (WARP on Windows, lavapipe elsewhere)
    gl: bool = False  # needs OpenGL 3.3 (Mesa's software driver on a Windows runner)
    ignore: tuple = ()  # stderr lines that match one of these are not failures
    settle: float = 4.0  # seconds before the window is expected
    slow: bool = False  # draws a few frames a second on a software GPU: a short plan and long waits
    heavy: bool = False  # frames take minutes on a software GPU at some window sizes: run only with --heavy
    timed: bool = False  # ends by itself after a fixed time, so exiting with 0 before the plan ends is a pass
    reason: str = ""  # why a platform is left out


APPS = [
    App("ui-gallery", "examples/ui-gallery/main.jai", gpu=True),
    App("editor", "examples/editor/main.jai", env={"JAI_EDITOR_SERVER": "off"}, gpu=True),
    App("imageview", "examples/imageview/main.jai", args=["{repo}/examples/textured-cube/assets"], gpu=True),
    App("music", "examples/music/main.jai", prepare="music_library", gpu=True),
    App("traceview", "examples/traceview/main.jai", prepare="trace", gpu=True),
    App("term", "examples/term/main.jai", platforms=("macos", "linux"), gpu=True,
        reason="Windows has no terminal emulator backend; the example only type-checks there"),
    App("chip8", "examples/chip8/main.jai", args=["--no-audio"], prepare="chip8_rom", gl=True),
    App("game2d", "examples/game2d/game/main.jai", args=["--no-audio", "--no-hot-reload", "--seed", "7"],
        cwd="examples/game2d/game", gl=True),
    App("game3d", "examples/game3d/game/main.jai", args=["--fallback-adapter"], gpu=True),
    App("textured-cube", "examples/textured-cube/main.jai", cwd="examples/textured-cube", gpu=True),
    App("webgpu-triangle", "examples/webgpu-triangle/main.jai", gpu=True),
    App("webgpu-raymarch", "examples/webgpu-raymarch/main.jai", gpu=True),
    App("raymarch-gpu", "examples/raymarch-gpu/main.jai", gpu=True, timed=True),
    App("engine-editor", "examples/engine/editor/main.jai", cwd="examples/engine/editor", gpu=True, slow=True, heavy=True),
    App("engine-hello", "examples/engine/games/hello/main.jai", cwd="examples/engine/games/hello", gpu=True, slow=True),
    App("engine-nav-demo", "examples/engine/games/nav_demo/main.jai", cwd="examples/engine/games/nav_demo", gpu=True, slow=True),
    App("engine-net-minimal", "examples/engine/games/net_minimal/main.jai", cwd="examples/engine/games/net_minimal", gpu=True, slow=True),
    App("engine-particles", "examples/engine/games/particles_demo/main.jai", cwd="examples/engine/games/particles_demo", gpu=True, slow=True, heavy=True),
    App("engine-web-demo", "examples/engine/games/web_demo/main.jai", cwd="examples/engine/games/web_demo", gpu=True, slow=True),
    App("engine-arena", "examples/engine/games/arena/main.jai", cwd="examples/engine/games/arena", gpu=True, slow=True),
]

# Windowed programs the harness does not drive, and why.
NOT_DRIVEN = {
    "examples/engine/games/scripted_demo": "built by build.jai with its scripts, which the harness does not run",
    "examples/engine/games/showcase": "built by build.jai with its scripts, which the harness does not run",
}

# Test programs that open a window by themselves. `jacket test` runs them, and they feed their own
# events, so the harness has nothing to add to them.
SELF_DRIVEN_TESTS = [
    "stdlib/Extensions/Desktop/tests",
    "stdlib/Input/tests",
    "stdlib/Window_Creation/tests",
    "stdlib/Simp/tests",
    "stdlib/Extensions/UI/tests",
]


def by_name(name):
    for app in APPS:
        if app.name == name:
            return app
    raise KeyError(name)


def for_platform(platform, heavy=False):
    """The apps that run on `platform`; the heavy ones only when asked for."""
    return [app for app in APPS if platform in app.platforms and (heavy or not app.heavy)]


def inventory():
    """`(name, source, platforms)` of every driven app, for the docs and the unit test."""
    return [(app.name, app.source, app.platforms) for app in APPS]


def exists(repo, app):
    return (Path(repo) / app.source).is_file()
