import ctypes
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
sys.path.insert(1, str(Path(__file__).resolve().parent))

import apps
import crash
import gui_smoke
import plan
import widgets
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

    def report_handle(self, window):
        return window

    def content_sizes(self, sizes):
        pass

    def clear_of_buttons(self, window, x, y):
        return x, y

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

    def test_a_program_that_stays_open_says_what_it_was_doing(self):
        desktop = FakeDesktop([[5]], [5])
        desktop.request_close = desktop.force_close = lambda window: None
        run = fake_run(desktop, 5)
        with self.assertRaisesRegex(gui_smoke.Failure, "(?s)did not exit.*described"):
            run.close()


class PlaceTests(unittest.TestCase):
    """A window dragged past the place it had has widgets no click reaches."""

    def after_a_move_to(self, rect):
        desktop = FakeDesktop([[1]], [1])
        desktop.client_rect = lambda window: rect
        shifts = []
        desktop.shift = lambda window, dx, dy: shifts.append((dx, dy))
        run = fake_run(desktop, 1)
        run.args.pace, run.resize_wait, run.place = 0, 0, (0, 25, 1024, 680)
        self.assertEqual(run.put_back(), bool(shifts))
        return shifts

    def test_a_window_dragged_under_the_dock_is_put_back(self):
        self.assertEqual(self.after_a_move_to((396, 680, 1024, 680)), [(-396, -655)])

    def test_a_window_in_its_place_or_a_smaller_one_there_stays(self):
        self.assertEqual(self.after_a_move_to((0, 25, 1024, 680)), [])
        self.assertEqual(self.after_a_move_to((100, 100, 400, 300)), [])

    def test_a_window_that_grew_where_it_is_stays(self):
        self.assertEqual(self.after_a_move_to((0, 25, 1200, 800)), [])


class CrashReportTests(unittest.TestCase):
    REPORT = '{"app_name":"nav"}\n' + json.dumps({
        "pid": 41,
        "exception": {"type": "EXC_BREAKPOINT", "signal": "SIGTRAP"},
        "asi": {"CoreFoundation": ["CFRelease() called with NULL"]},
        "faultingThread": 1,
        "usedImages": [{"name": "CoreFoundation"}, {"name": "nav"}],
        "threads": [{"frames": []}, {"queue": "main", "frames": [
            {"imageIndex": 0, "symbol": "CFRelease", "symbolLocation": 44}, {"imageIndex": 1, "imageOffset": 4096}]}],
    })

    def test_the_summary_names_the_signal_the_message_and_the_crashing_thread(self):
        self.assertEqual(crash.summary(self.REPORT, 41).splitlines(), [
            "crash: EXC_BREAKPOINT (SIGTRAP)", "CFRelease() called with NULL", "thread 1 main:",
            "  CoreFoundation  CFRelease + 44", "  nav  +0x1000"])

    def test_another_process_and_a_half_written_report_are_passed_over(self):
        self.assertIsNone(crash.summary(self.REPORT, 42))
        self.assertIsNone(crash.summary(self.REPORT[:-20], 41))


class CloseTests(unittest.TestCase):
    """A program with unsaved changes may ask before it closes; the harness answers as a user would."""

    def run_asked(self, labels, sends=True, resized=False):
        clicks = []
        desktop = FakeDesktop([[5]], [5])
        desktop.client_rect = lambda window: (100, 200, 800, 600)
        if resized:
            # As the macOS driver: the content ends at the window's bottom, 800 down the screen.
            sizes = {5: (800, 1100)}
            desktop.content_sizes = sizes.update
            desktop.client_rect = lambda window: (100, 800 - sizes[window][1], 800, sizes[window][1])
        desktop.focus = lambda window: None
        desktop.move = lambda x, y: clicks.append((x, y))
        desktop.button = lambda name, down: clicks.append((name, down)) or sends
        run = fake_run(desktop, 5)
        run.app = apps.App("fake", "x.jai", widgets=True)
        buttons = [{"id": label, "kind": "BUTTON", "label": label, "rect": [0, 0, 80, 20], "point": [40, 10 + 30 * i],
                    "state": "visible", "flags": []} for i, label in enumerate(labels)]
        with tempfile.TemporaryDirectory() as folder:
            run.report_path = Path(folder) / "report.json"
            run.report_path.write_text(json.dumps({"version": widgets.REPORT_VERSION, "events": 1, "windows": [
                {"handle": 5, "width": 800, "height": 300 if resized else 600, "focus": "", "widgets": buttons}]}), encoding="utf-8")
            return run.discard_unsaved(), clicks

    def test_the_button_that_discards_is_clicked(self):
        answered, clicks = self.run_asked(["Save all", "Discard changes", "Cancel"])
        self.assertTrue(answered)
        self.assertEqual(clicks, [(140, 240), ("left", True), ("left", False)])

    def test_the_engine_editor_names_the_button_after_what_was_asked(self):
        answered, clicks = self.run_asked(["Cancel", "Close Without Saving"])
        self.assertTrue(answered)
        self.assertEqual(clicks, [(140, 240), ("left", True), ("left", False)])

    def test_the_click_goes_by_the_window_size_of_the_report_it_reads(self):
        # The window was resized after the last report of an action: macOS counts a button's place down from the
        # top of the content, which it finds from the reported height.
        answered, clicks = self.run_asked(["Discard changes"], resized=True)
        self.assertTrue(answered)
        self.assertEqual(clicks[0], (140, 510))

    def test_a_press_the_driver_keeps_back_does_not_count_as_an_answer(self):
        answered, _ = self.run_asked(["Discard changes"], sends=False)
        self.assertFalse(answered)

    def test_a_program_that_asks_nothing_is_not_clicked(self):
        self.assertEqual(self.run_asked(["Save all", "Open File"]), (False, []))


@unittest.skipUnless(sys.platform == "darwin", "needs CoreGraphics")
class MacEventTests(unittest.TestCase):
    """The events the macOS driver builds, read back from CoreGraphics. Nothing is posted."""

    CLICK_STATE, BUTTON_NUMBER, SCROLL_VERTICAL, SCROLL_HORIZONTAL = 1, 3, 11, 12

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
        desktop.pressed, desktop.clicks = None, 1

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

    def test_a_maximize_is_a_double_click_on_the_title_bar(self):
        counts, post = [], self.desktop.post
        self.desktop.bounds = lambda _: (100.0, 40.0, 400.0, 300.0)

        def count(event):
            import macos

            counts.append(macos.cg.CGEventGetIntegerValueField(event, self.CLICK_STATE))
            post(event)

        self.desktop.post = count
        self.desktop.maximize((1, 2))
        self.assertEqual(counts[1:], [1, 1, 2, 2])  # after the move: two presses and releases
        self.desktop.move(10, 10)
        self.desktop.button("left", True)
        self.assertEqual(counts[-1], 1)

    def title_bar(self, left, moves):
        """A window whose left edge is at `left[0]`, moved by a drag as the window server does it (when `moves`)."""
        pressed, dragged = [], []
        desktop = self.desktop
        desktop.focus = lambda _: None
        desktop.bounds = lambda _: (left[0], 40.0, 243.0, 600.0)

        move = desktop.move

        def button(name, down):
            pressed.append((down, desktop.position))
            # The window server moves a window when it saw the pointer on the way, not when it jumped to the end.
            if moves and not down and len(dragged) > 1:
                left[0] += desktop.position[0] - pressed[-2][1][0]
            dragged.clear()

        def moved(x, y):
            move(x, y)
            dragged.append((x, y))

        desktop.button, desktop.move = button, moved
        return pressed

    def test_a_window_off_the_left_edge_is_dragged_back_before_it_is_closed(self):
        window, left = (1, 2), [-42.0]
        desktop = self.desktop
        pressed = self.title_bar(left, moves=True)
        desktop.request_close(window)
        self.assertGreaterEqual(left[0], 0)
        self.assertEqual(pressed[-1], (False, (left[0] + 14, 54.0)))

    def test_the_close_button_is_aimed_at_where_a_dragged_window_stops(self):
        left = [-51.0]
        pressed = self.title_bar(left, moves=True)
        # The window server moves the window over several reads: part of the way first, then the rest.
        positions = [12.0, 18.0]
        self.desktop.bounds = lambda _: (positions.pop(0) if left[0] > -51.0 and positions else left[0], 40.0, 243.0, 600.0)
        with mock.patch("macos.time.sleep"):
            self.desktop.request_close((1, 2))
        self.assertEqual(pressed[-1], (False, (left[0] + 14, 54.0)))

    def test_a_window_that_stays_off_the_screen_fails_without_a_click(self):
        pressed = self.title_bar([-42.0], moves=False)
        with mock.patch("macos.time.sleep"), self.assertRaisesRegex(gui_smoke.Failure, "still off the screen.*x -42"):
            self.desktop.request_close((1, 2))
        self.assertEqual(len(pressed), 2)  # the drag, and no click where the button is not

    def test_the_wheel_turns_both_ways_by_what_was_asked(self):
        self.desktop.wheel(2, -3)
        self.assertEqual(self.events[-1][1][1:], [-3, 2])


def entry(identity, label="", state="visible", flags=("press",), rect=(10, 10, 20, 10)):
    point = [rect[0] + 1, rect[1] + 1] if state == "visible" else [-1, -1]
    return {"id": identity, "kind": "BUTTON", "label": label or identity, "rect": list(rect), "point": point,
            "state": state, "flags": list(flags)}


def report_text(entries, events=0, focus="", version=1):
    return json.dumps({"version": version, "events": events,
                       "windows": [{"handle": 7, "width": 200, "height": 100, "focus": focus, "widgets": entries}]})


class FakeProgram:
    """A window with a menu (its rows close it), a text field, a list that scrolls and a close button."""

    def __init__(self):
        self.menu = False
        self.offset = 0
        self.focus = ""
        self.used = []

    def report(self):
        rows = [entry("menu", "File"), entry("field", flags=("press", "focus", "text")),
                entry("x", "Close", flags=("press", "close"), rect=(180, 0, 20, 10)),
                entry("quit", "Quit"), entry("off", flags=("disabled",)),
                entry("list", flags=("scroll",), rect=(0, 40, 100, 60))]
        for i in range(4):
            shown = self.offset <= i < self.offset + 2
            rows.append(entry(f"row {i}", state="visible" if shown else "clipped"))
        if self.menu:
            for row in rows:
                row["state"] = "covered"
            rows += [entry(f"main/popup/{name}") for name in ("open", "copy", "paste")]
        return widgets.parse_report(report_text(rows, len(self.used), self.focus))

    def apply(self, action):
        self.used.append(action)
        if action.kind == "click":
            if action.widget == "menu":
                self.menu = True
            elif action.widget.startswith("main/popup/"):
                self.menu = False
            elif action.widget == "field":
                self.focus = "field"
        elif action.kind == "escape":
            self.menu = False
        elif action.kind == "tab":
            self.focus = "field"
        elif action.kind == "scroll":
            self.offset = max(0, min(2, self.offset - action.args["dy"] // 3 * 2))


def explore(seed, budget=200):
    program, explorer = FakeProgram(), widgets.Explorer(seed, budget, "linux")
    while (action := explorer.next(program.report())) is not None:
        program.apply(action)
    return program, explorer


class ReportTests(unittest.TestCase):
    def test_a_report_reads_back(self):
        report = widgets.parse_report(report_text([entry("a", "Add")], events=3, focus="a"))
        self.assertEqual((report.events, report.focus, report.size), (3, "a", {7: (200, 100)}))
        self.assertEqual((report.widgets[0].label, report.widgets[0].point, report.widgets[0].window), ("Add", (11, 11), 7))

    def test_another_version_or_a_broken_file_is_refused(self):
        with self.assertRaisesRegex(widgets.ReportError, "version 2"):
            widgets.parse_report(report_text([], version=2))
        with self.assertRaises(widgets.ReportError):
            widgets.parse_report('{"version": 1')


class ExplorerTests(unittest.TestCase):
    def test_every_reachable_widget_is_visited_and_the_rest_say_why(self):
        _, explorer = explore(3)
        coverage = explorer.coverage()
        self.assertEqual(explorer.clicked, {"menu", "field", "row 0", "row 1", "row 2", "row 3",
                                            "main/popup/open", "main/popup/copy", "main/popup/paste"})
        self.assertIn("field", explorer.keyboard)
        self.assertIn("field", explorer.typed)
        self.assertEqual(explorer.skipped(), {"x": widgets.RULES[0].reason, "quit": "ends the program", "off": "disabled"})
        self.assertEqual((coverage["seen"], coverage["skipped"]), (13, 3))
        self.assertIn("13 seen", explorer.summary())

    def test_the_same_seed_gives_the_same_actions(self):
        first, second, other = (explore(seed)[0].used for seed in (5, 5, 6))
        self.assertEqual(first, second)
        self.assertNotEqual(first, other)

    def test_the_budget_ends_the_run_and_is_named(self):
        _, explorer = explore(1, budget=3)
        self.assertEqual(len(explorer.taken), 3)
        self.assertIn("the action budget was spent", explorer.skipped().values())

    def test_a_run_out_of_time_names_it_for_what_was_not_reached(self):
        program, explorer = FakeProgram(), widgets.Explorer(1, 200, "linux")
        program.apply(explorer.next(program.report()))
        explorer.next(program.report())
        explorer.ran_out_of_time()
        reasons = set(explorer.skipped().values())
        self.assertIn("not reached before the time limit", reasons)
        self.assertNotIn("gone before it could be clicked", reasons)

    def test_a_focused_field_out_of_view_is_not_typed_into(self):
        report = widgets.parse_report(report_text([entry("f", flags=("press", "focus", "text"), state="clipped")], focus="f"))
        action = widgets.Explorer(1, 10, "linux").next(report)
        self.assertNotEqual(action.kind, "type")

    def test_tabs_come_after_the_view_and_destructive_controls_last(self):
        rows = [entry("t", "Other", flags=("press",)), entry("c", "Close"), entry("a", "Add"), entry("d", "Delete row")]
        rows[0]["kind"] = "TAB"
        report = widgets.parse_report(report_text(rows))
        for seed in range(8):
            explorer = widgets.Explorer(seed, 4, "linux")
            order = [explorer.next(report).widget for _ in range(4)]
            self.assertEqual(order[:2], ["a", "t"])
            self.assertEqual(set(order[2:]), {"c", "d"})

    def test_every_row_of_a_menu_that_closes_is_reached_by_opening_it_again(self):
        rows = [f"main/popup/{i}" for i in range(8)]
        for opening in ("click", "context"):
            shown, used = False, set()
            explorer = widgets.Explorer(3, 100, "linux")
            flags = ("press",) if opening == "click" else ("context",)
            while True:
                entries = [entry("menu", flags=flags, state="covered" if shown else "visible")]
                entries += [entry(row) for row in rows] if shown else []
                action = explorer.next(widgets.parse_report(report_text(entries)))
                if action is None:
                    break
                if action.widget == "menu" and action.kind == opening:
                    shown = True
                elif action.kind == "click" and action.widget in rows:
                    shown, used = False, used | {action.widget}
                elif action.kind == "escape":
                    shown = False
            self.assertEqual(used, set(rows), opening)

    def test_the_keyboard_walk_does_not_wait_for_every_click(self):
        report = widgets.parse_report(report_text([entry(f"b{i}", flags=("press", "focus")) for i in range(40)]))
        explorer = widgets.Explorer(1, 12, "linux")
        kinds = [explorer.next(report).kind for _ in range(12)]
        self.assertIn("tab", kinds)
        self.assertIn("click", kinds)

    def test_no_random_input_uses_a_widget_that_is_left_alone(self):
        report = widgets.parse_report(report_text([entry("x", "Close", flags=("press", "close"), rect=(0, 0, 200, 100))],
                                                  focus="x"))
        explorer = widgets.Explorer(2, 10, "linux")
        explorer.observe(report)
        for _ in range(3000):
            action = explorer.random_action(report)
            if action:
                self.assertNotIn(action.args["kind"], ("click", "drag"))
                if action.args["kind"] == "key":
                    self.assertNotIn(action.args["name"], widgets.ACTIVATING)

    def test_no_random_input_opens_the_system_menu_on_windows(self):
        report = widgets.parse_report(report_text([entry("a", "Add")]))
        for platform, opens in (("windows", False), ("linux", True)):
            explorer = widgets.Explorer(2, 10, platform)
            explorer.observe(report)
            actions = [explorer.random_action(report) for _ in range(6000)]
            menu = [a for a in actions if a and a.args.get("name") == "space" and "alt" in a.args.get("modifiers", "")]
            self.assertEqual(bool(menu), opens, platform)

    def test_native_dialogs_are_left_alone_where_they_block(self):
        row = widgets.parse_report(report_text([entry("o", "Open File…")])).widgets[0]
        self.assertIsNone(widgets.forbidden(row, "linux"))
        self.assertIsNotNone(widgets.forbidden(row, "windows"))

    def test_an_action_survives_the_record(self):
        action = widgets.Action("type", "field", {"text": "é", "enter": True})
        self.assertEqual(widgets.Action.from_record(json.loads(json.dumps(action.record()))), action)


@unittest.skipUnless(sys.platform == "darwin", "the macOS driver loads Apple's frameworks")
class MacDriverTests(unittest.TestCase):
    def test_the_content_starts_where_the_reported_height_puts_it(self):
        import macos

        desktop = macos.MacDesktop.__new__(macos.MacDesktop)
        desktop.sizes = {}
        desktop.bounds = lambda window: (10.0, 25.0, 800.0, 684.0)
        window = (41, 7)
        self.assertEqual(desktop.client_rect(window), (10, 53, 800, 656))  # unreported: the system's title bar
        desktop.content_sizes({41: (800, 656)})
        self.assertEqual(desktop.client_rect(window), (10, 53, 800, 656))
        desktop.content_sizes({41: (800, 684)})
        self.assertEqual(desktop.client_rect(window), (10, 25, 800, 684))  # an integrated title bar
        self.assertEqual(desktop.clear_of_buttons(window, 20, 30), (10 + macos.TRAFFIC_LIGHTS, 30))  # off the close button
        self.assertEqual(desktop.clear_of_buttons(window, 400, 30), (400, 30))
        self.assertEqual(desktop.clear_of_buttons(window, 20, 200), (20, 200))

    def test_a_modal_panel_is_one_of_the_programs_windows(self):
        import macos

        desktop = macos.MacDesktop.__new__(macos.MacDesktop)
        desktop.target, desktop.position, desktop.dock = 7, (200.0, 200.0), (40.0, 700.0, 900.0, 60.0)
        panel = (43, 7, 8, (112.0, 84.0, 800.0, 448.0))  # an `NSSavePanel` run modally
        own = (41, 7, 0, (10.0, 25.0, 800.0, 684.0))
        menu = (44, 7, 101, (10.0, 25.0, 200.0, 300.0))
        other = (45, 9, 0, (0.0, 0.0, 1440.0, 900.0))
        desktop.on_screen = lambda: [menu, panel, own, other]
        self.assertEqual(desktop.windows_of(7), [(41, 7), (43, 7)])
        self.assertTrue(desktop.over_target())
        self.assertTrue(desktop.target_in_front())  # so Escape reaches the panel

    def test_a_press_on_the_dock_is_not_the_programs(self):
        import macos

        desktop = macos.MacDesktop.__new__(macos.MacDesktop)
        desktop.target, desktop.dock = 7, (36.0, 706.0, 956.0, 62.0)
        desktop.on_screen = lambda: [(41, 7, 0, (396.0, 680.0, 1024.0, 700.0))]
        desktop.position = (500.0, 720.0)
        self.assertFalse(desktop.over_target())
        desktop.position = (500.0, 690.0)
        self.assertTrue(desktop.over_target())

    def test_a_press_on_the_title_bar_misses_the_window_buttons(self):
        import macos

        class Window:
            width = 720.0

            def bounds(self, window):
                return 799.0, 79.0, self.width, 468.0

            def resize(self, window, width, height):
                self.width = width

        desktop = Window()
        title_point = macos.MacDesktop.title_point
        self.assertEqual(title_point(desktop, None, 0.5), (1159, 93))
        self.assertEqual(title_point(desktop, None, 0.1), (799 + macos.TRAFFIC_LIGHTS, 93))
        # At 73 points the buttons fill the bar, and a double click in its middle minimises the window.
        desktop.width = 73.0
        x, _ = title_point(desktop, None, 0.5)
        self.assertGreater(desktop.width, 73.0)
        self.assertGreaterEqual(x - 799, macos.TRAFFIC_LIGHTS)


class Win32ClickTests(unittest.TestCase):
    def test_a_press_the_taskbar_would_take_is_not_sent(self):
        # A window larger than the screen's work area reaches under the taskbar, and a click there takes the
        # keyboard from the program for the rest of the run.
        with mock.patch.object(ctypes, "WinDLL", create=True), mock.patch.object(ctypes, "WINFUNCTYPE", create=True), \
                mock.patch.dict(sys.modules):
            import win32

            desktop, sent = win32.Win32Desktop(), []
            desktop.target = 7
            with mock.patch.object(win32, "send", lambda *inputs: sent.extend(inputs)):
                desktop.pointer_owner = lambda: 3  # the taskbar's process
                self.assertFalse(desktop.button("left", True))
                self.assertFalse(desktop.button("left", False))
                self.assertEqual(sent, [])
                desktop.pointer_owner = lambda: 7
                self.assertTrue(desktop.button("left", True))
                desktop.pointer_owner = lambda: 3  # a drag that ends outside still lets go
                self.assertTrue(desktop.button("left", False))
                self.assertEqual(len(sent), 2)


@unittest.skipUnless(sys.platform.startswith("linux"), "needs libX11")
class X11ThreadReportTests(unittest.TestCase):
    def test_a_machine_without_gdb_is_told_what_to_install(self):
        import x11

        with mock.patch.object(x11.shutil, "which", lambda name: None):
            self.assertIn("apt-get install gdb", x11.thread_report(1))

    @unittest.skipUnless(shutil.which("gdb"), "needs gdb")
    def test_the_report_shows_each_threads_calls_or_how_to_allow_it(self):
        import x11

        with subprocess.Popen(["sleep", "60"]) as child:
            report = x11.thread_report(child.pid)
            child.kill()
        self.assertRegex(report, r"(?s)^Thread .*#0|ptrace_scope=0")

    def test_a_failed_attach_says_how_to_allow_it(self):
        import x11

        refused = subprocess.CompletedProcess([], 1, "", "ptrace: Operation not permitted.\n")
        with mock.patch.object(x11.shutil, "which", lambda name: "gdb"), \
                mock.patch.object(x11.subprocess, "run", lambda *a, **k: refused):
            self.assertIn("ptrace_scope=0", x11.thread_report(1))

    def test_a_refusal_gdb_explains_on_stdout_is_reported_with_how_to_allow_it(self):
        import x11

        # What gdb 15 prints when the kernel refuses the attach: the errno it names is not the reason.
        out = "Could not attach to process.  Check the setting of /proc/sys/kernel/yama/ptrace_scope.\n"
        refused = subprocess.CompletedProcess([], 0, out, "ptrace: Inappropriate ioctl for device.\n")
        with mock.patch.object(x11.shutil, "which", lambda name: "gdb"), \
                mock.patch.object(x11.subprocess, "run", lambda *a, **k: refused):
            report = x11.thread_report(1)
        self.assertIn("Could not attach to process.", report)
        self.assertIn("Inappropriate ioctl", report)
        self.assertIn("ptrace_scope=0", report)


class SandboxTests(unittest.TestCase):
    @unittest.skipIf(os.name == "nt", "the stand-ins are shell scripts")
    def test_the_terminal_shell_runs_nothing_and_openers_only_record(self):
        with tempfile.TemporaryDirectory() as folder:
            work = Path(folder)
            env = {**os.environ, **gui_smoke.sandbox(work, os.environ["PATH"], "linux")}
            marker = work / "ran"
            subprocess.run([env["SHELL"]], input=f"touch {marker}\n", env=env, text=True, encoding="utf-8", capture_output=True, check=True)
            subprocess.run(["xdg-open", "https://example.invalid"], env=env, capture_output=True, check=False)
            self.assertFalse(marker.exists())
            log = (work / "blocked.log").read_text(encoding="utf-8")
            self.assertIn("typed: touch", log)
            self.assertIn("xdg-open https://example.invalid", log)
            self.assertTrue(env["HOME"].startswith(folder))


class ScreenDesktop(FakeDesktop):
    """A desktop over `FakeProgram`: input reaches the program, which writes its report as a real one does."""

    def __init__(self, program, path):
        super().__init__([[7]], [7])
        self.program, self.path, self.pointer, self.events = program, path, (0, 0), 0
        self.window_steps = []  # (operation, how many inputs the program had had)
        self.write()

    def write(self):
        rows = [{"id": w.id, "kind": w.kind, "label": w.label, "rect": list(w.rect),
                 "point": [index, index] if w.visible else [-1, -1],  # a place of its own, so a click lands on one
                 "state": w.state, "flags": sorted(w.flags)} for index, w in enumerate(self.program.report().widgets)]
        data = json.loads(report_text(rows, focus=self.program.focus))
        data["events"] = self.events
        self.path.write_text(json.dumps(data), encoding="utf-8")

    def send(self, action):
        self.events += 1
        self.program.apply(action)
        self.write()

    def under_pointer(self):
        x, y = self.pointer[0] - 100, self.pointer[1] - 50
        widgets_now = self.program.report().widgets
        return widgets_now[x].id if x == y and 0 <= x < len(widgets_now) else ""

    def client_rect(self, window):
        return 100, 50, 200, 100

    def frame_point(self, window, spot):
        return 0, 0

    def focus(self, window):
        pass

    def maximize(self, window):
        self.window_steps.append(("maximize", len(self.program.used)))

    def resize(self, window, width, height):
        self.window_steps.append(("resize", len(self.program.used)))

    def move(self, x, y):
        self.pointer = (x, y)
        self.events += 1
        self.write()

    def button(self, name, down):
        if not down:
            self.send(widgets.Action("click" if name == "left" else "context", self.under_pointer()))

    def wheel(self, dx, dy):
        self.send(widgets.Action("scroll", "list", {"dy": dy}))

    def key(self, name, down):
        if not down and name in ("tab", "escape"):
            self.send(widgets.Action(name))

    def text(self, text):
        self.send(widgets.Action("type"))

    def __getattr__(self, name):  # window operations, which do nothing here
        return lambda *args: None


class ExplorationTests(unittest.TestCase):
    def run_exploration(self, work, replay=None, frozen=False):
        args = gui_smoke.parse_args(["--jaic", "jaic", "--actions", "80", "--pace", "0", "--seed", "4"]
                                    + (["--replay", str(replay)] if replay else []))
        run = gui_smoke.Run(apps.App("fake", "x.jai", widgets=True), args, None, work)
        run.work.mkdir(parents=True, exist_ok=True)
        program = FakeProgram()
        run.desktop = ScreenDesktop(program, run.report_path)
        run.process, run.window, run.exe, run.started = FakeProcess(), 7, "fake.exe", 0
        run.output_tail = lambda: ""
        run.resize_wait = 0
        if frozen:
            run.report_wait, run.desktop.write, run.args.hang_timeout, run.args.window_timeout = 0.01, lambda: None, 0, 0.05
        run.explore()
        return run, program

    def test_the_runner_clicks_what_is_reported_and_a_replay_does_the_same(self):
        with tempfile.TemporaryDirectory() as folder:
            run, program = self.run_exploration(Path(folder) / "first")
            self.assertEqual(run.explorer.clicked - {a.widget for a in program.used if a.kind == "click"}, set())
            self.assertNotIn("x", {a.widget for a in program.used})
            again, replayed = self.run_exploration(Path(folder) / "second", replay=run.work / "actions.jsonl")
            self.assertEqual([(a.kind, a.widget) for a in replayed.used], [(a.kind, a.widget) for a in program.used])

    def test_a_report_that_stops_changing_fails_the_run(self):
        with tempfile.TemporaryDirectory() as folder:
            with self.assertRaisesRegex(gui_smoke.Failure, "has not changed"):
                self.run_exploration(Path(folder), frozen=True)

    def test_the_window_is_maximised_first_and_toured_after(self):
        with tempfile.TemporaryDirectory() as folder:
            run, program = self.run_exploration(Path(folder))
            steps = run.desktop.window_steps
            self.assertEqual(steps[0], ("maximize", 0))
            self.assertTrue(all(used >= len(run.explorer.clicked) for name, used in steps[1:]), steps)

    def test_an_action_after_a_restart_goes_to_the_new_window(self):
        with tempfile.TemporaryDirectory() as folder:
            run, _ = self.run_exploration(Path(folder))
            run.desktop.lists, run.window = [[8]], 7
            run.act(widgets.Action("tab"))
            self.assertEqual(run.window, 8)

    def test_a_finding_names_the_widget_the_seed_and_the_replay(self):
        with tempfile.TemporaryDirectory() as folder:
            run, _ = self.run_exploration(Path(folder))
            run.current_action = widgets.Action("click", "row 1")
            finding = run.finding()
            for part in ("widget: row 1", "seed 4", "actions.jsonl", "--replay"):
                self.assertIn(part, finding)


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
