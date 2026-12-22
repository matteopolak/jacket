import re
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
sys.path.insert(1, str(Path(__file__).resolve().parent))

import apps
import gui_smoke
import plan
from toolkit.repo import ROOT

WINDOW_CALLS = re.compile(r"\b(run_app|run_game|create_window)\s*\(")


class PlanTests(unittest.TestCase):
    def test_same_seed_same_plan(self):
        self.assertEqual(plan.make_plan("7:ui", 80), plan.make_plan("7:ui", 80))

    def test_different_seeds_differ(self):
        self.assertNotEqual(plan.make_plan("7:ui", 80), plan.make_plan("8:ui", 80))

    def test_plan_ends_by_closing(self):
        steps = plan.make_plan("1:a", 5)
        self.assertEqual([s.kind for s in steps[-2:]], ["restore", "close"])

    def test_sweep_clicks_every_grid_cell_and_visits_the_frame(self):
        steps = plan.make_plan("1:a", 0, grid=(3, 2))
        clicks = [(s.args["x"], s.args["y"]) for s in steps if s.kind == "click"]
        self.assertEqual(clicks, plan.grid_points(3, 2))
        spots = {s.args["spot"] for s in steps if s.kind == "frame_move"}
        self.assertEqual(spots, set(plan.FRAME_SPOTS))

    def test_every_plan_tours_the_window_operations(self):
        kinds = [s.kind for s in plan.make_plan("9:a", 0)]
        for kind in ("maximize", "minimize", "resize", "drag_resize", "title_drag", "focus_loss"):
            self.assertIn(kind, kinds)

    def test_presses_start_inside_the_client_area(self):
        for step in plan.make_plan("6:a", 3000):
            if step.kind in ("click", "hold", "drag"):
                self.assertTrue(0 <= step.args["x"] <= 1 and 0 <= step.args["y"] <= 1, step)

    def test_a_long_plan_uses_every_kind_of_input(self):
        kinds = {s.kind for s in plan.make_plan("1:a", 4000)}
        wanted = {name for name, _ in plan.WEIGHTS} - {"double", "combo"} | {"click", "key"}
        self.assertTrue(wanted <= kinds, wanted - kinds)

    def test_random_keys_never_quit_or_open_dialogs(self):
        for step in plan.make_plan("3:a", 2000):
            if step.kind == "key":
                self.assertNotEqual(step.args["name"], "escape")
                if "ctrl" in step.args.get("modifiers", ""):
                    self.assertNotIn(step.args["name"], {"o", "n", "s", "w", "q"})

    def test_coordinates_stay_near_the_window(self):
        for step in plan.make_plan("5:a", 2000):
            for key in ("x", "y", "x2", "y2"):
                if key in step.args:
                    self.assertTrue(-0.5 < step.args[key] < 1.5, step)


class FakeProcess:
    pid = 1

    def poll(self):
        return None

    def wait(self, timeout=None):
        raise gui_smoke.subprocess.TimeoutExpired("fake", timeout)


class FakeDesktop:
    """Windows of one program: `windows_of` returns the lists in turn (the last one for good), `answering` are the windows that reply."""

    def __init__(self, windows, answering):
        self.lists = [list(w) for w in windows]
        self.answering = set(answering)
        self.described = False

    def windows_of(self, pid):
        return self.lists.pop(0) if len(self.lists) > 1 else list(self.lists[0])

    def responsive(self, window, timeout):
        return window in self.answering

    def describe(self, window):
        self.described = True
        return "described"

    def dismiss(self, window):
        pass


def fake_run(desktop, window):
    args = type("Args", (), {"hang_timeout": 0.2})()
    run = gui_smoke.Run(apps.App("fake", "x.jai"), args, desktop, Path("."))
    run.process = FakeProcess()
    run.window = window
    run.exe = "fake.exe"
    run.started = 0
    run.output_tail = lambda: ""
    return run


class HealthTests(unittest.TestCase):
    def test_a_window_that_answers_is_healthy(self):
        run = fake_run(FakeDesktop([[5]], [5]), 5)
        run.check_healthy("step")
        self.assertEqual(run.window, 5)

    def test_a_window_that_stays_but_does_not_answer_is_a_hang(self):
        desktop = FakeDesktop([[5]], [])
        run = fake_run(desktop, 5)
        with self.assertRaisesRegex(gui_smoke.Failure, "hung"):
            run.check_healthy("step")
        self.assertTrue(desktop.described)

    def test_a_window_handed_over_to_a_new_one_is_followed(self):
        """A program that restarts into another build closes its window and opens a new one: not a hang."""
        desktop = FakeDesktop([[5], [9]], [9])  # window 5 is listed, then gone with window 9 in its place
        run = fake_run(desktop, 5)
        run.check_healthy("step")
        self.assertEqual(run.window, 9)

    def test_a_restart_has_the_hang_timeout_to_open_its_new_window(self):
        """A program that replaces its own process shows no window at all until the new one has started."""
        clock = [0.0]
        desktop = FakeDesktop([[]] * 40 + [[9]], [9])  # 10 s with no window, on the clock below
        run = fake_run(desktop, 5)
        run.args.hang_timeout = 20
        with mock.patch.object(gui_smoke.time, "monotonic", lambda: clock[0]), \
                mock.patch.object(gui_smoke.time, "sleep", lambda s: clock.__setitem__(0, clock[0] + s)):
            run.check_healthy("step")
        self.assertEqual(run.window, 9)

    def test_a_window_that_goes_and_is_not_replaced_fails(self):
        desktop = FakeDesktop([[5], []], [])
        run = fake_run(desktop, 5)
        with self.assertRaisesRegex(gui_smoke.Failure, "disappeared"):
            run.check_healthy("step")


@unittest.skipUnless(sys.platform == "darwin", "needs CoreGraphics")
class MacEventTests(unittest.TestCase):
    """The events the macOS driver builds, read back from CoreGraphics. Nothing is posted."""

    BUTTON_NUMBER, SCROLL_VERTICAL, SCROLL_HORIZONTAL = 3, 11, 12

    def setUp(self):
        import ctypes

        import macos

        class Point(ctypes.Structure):
            _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]

        cg = macos.cg
        cg.CGEventGetLocation.argtypes, cg.CGEventGetLocation.restype = [ctypes.c_void_p], Point
        cg.CGEventGetIntegerValueField.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
        cg.CGEventGetIntegerValueField.restype = ctypes.c_int64
        self.events = []
        self.desktop = desktop = macos.MacDesktop.__new__(macos.MacDesktop)
        desktop.flags, desktop.position, desktop.down, desktop.target, desktop.held = 0, (0.0, 0.0), None, None, set()
        desktop.over_target = lambda: True

        def keep(event):
            point = cg.CGEventGetLocation(event)
            fields = (self.BUTTON_NUMBER, self.SCROLL_VERTICAL, self.SCROLL_HORIZONTAL)
            self.events.append(((point.x, point.y), [cg.CGEventGetIntegerValueField(event, f) for f in fields]))
            macos.cf.CFRelease(event)

        desktop.post = keep

    def test_a_mouse_event_is_where_the_pointer_was_sent(self):
        self.desktop.move(123, 45)
        self.assertEqual(self.events[-1][0], (123.0, 45.0))
        for number, name in enumerate(("left", "right", "middle")):
            self.desktop.button(name, True)
            self.desktop.button(name, False)
            for point, fields in self.events[-2:]:
                self.assertEqual((point, fields[0]), ((123.0, 45.0), number), name)

    def test_a_window_off_the_left_edge_is_dragged_back_before_it_is_closed(self):
        window, left, pressed = (1, 2), [-42.0], []
        desktop = self.desktop
        desktop.focus = lambda _: None
        desktop.bounds = lambda _: (left[0], 40.0, 243.0, 600.0)

        def button(name, down):
            pressed.append((down, desktop.position))
            if not down and pressed[-2][1] != desktop.position:  # a drag by the title bar moves the window
                left[0] += desktop.position[0] - pressed[-2][1][0]

        desktop.button = button
        desktop.request_close(window)
        self.assertGreaterEqual(left[0], 0)
        self.assertEqual(pressed[-1], (False, (left[0] + 14, 54.0)))

    def test_the_wheel_turns_both_ways_by_what_was_asked(self):
        self.desktop.wheel(2, -3)
        self.assertEqual(self.events[-1][1][1:], [-3, 2])


class InventoryTests(unittest.TestCase):
    def test_metal_is_not_asked_for_a_software_adapter(self):
        game = next(app for app in apps.APPS if app.name == "game3d")
        self.assertEqual(apps.arguments(game, "linux"), ["--fallback-adapter"])
        self.assertEqual(apps.arguments(game, "windows"), ["--fallback-adapter"])
        self.assertEqual(apps.arguments(game, "macos"), [])

    def test_every_app_source_exists(self):
        for app in apps.APPS:
            self.assertTrue(apps.exists(ROOT, app), app.source)

    def test_names_are_unique(self):
        names = [app.name for app in apps.APPS]
        self.assertEqual(len(names), len(set(names)))

    def test_every_windowed_example_is_listed(self):
        """A program under examples/ that opens a window must be driven here or say why it is not."""
        driven = {Path(app.source).parent.as_posix() for app in apps.APPS} | set(apps.NOT_DRIVEN)
        missing = []
        for main in sorted((ROOT / "examples").rglob("main.jai")):
            relative = main.relative_to(ROOT)
            if "tests" in relative.parts or "tools" in relative.parts:
                continue
            program = main.parent
            sources = [p for p in program.rglob("*.jai") if "tests" not in p.parts and "tools" not in p.parts]
            if not any(WINDOW_CALLS.search(p.read_text(encoding="utf-8", errors="replace")) for p in sources):
                continue
            if relative.parent.as_posix() not in driven:
                missing.append(relative.as_posix())
        self.assertEqual(missing, [], "windowed examples the harness neither drives nor excuses")


if __name__ == "__main__":
    unittest.main()
