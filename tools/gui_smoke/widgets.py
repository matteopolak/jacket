"""Choose what to do next in a program that reports its widgets (`Extensions/UI` with `JAI_UI_REPORT` set).

Nothing here touches a window: `Explorer.next` takes the latest report and returns the next `Action`, so the
logic is tested with a fake program. `gui_smoke.py` carries the actions out with a platform driver. The same
seed, app and reports give the same actions.
"""

import json
import random
from collections import Counter
from dataclasses import dataclass, field

from plan import TEXTS, Step, random_step

REPORT_VERSION = 1

# How often a random step comes between the chosen ones.
RANDOM_EVERY = 5
RANDOM_KINDS = ["move", "wheel", "key", "combo", "text", "compose", "click", "double", "drag", "idle"]

# One action in this many is a Tab while some widget has not had the keyboard focus.
TAB_EVERY = 4

# Labels of controls that take something away (a pane, a row, a file): clicked once nothing else is left.
DESTRUCTIVE = ("Close", "Delete", "Remove", "Pop out")

# Keys that activate the focused widget.
ACTIVATING = {"enter", "space"}


@dataclass(frozen=True)
class Widget:
    window: int  # the system window it is in, 0 when unknown
    id: str
    kind: str
    label: str
    rect: tuple  # x, y, width, height in window pixels
    point: tuple  # where a click reaches it; (-1, -1) when nowhere
    state: str  # visible, clipped or covered
    flags: frozenset

    @property
    def visible(self):
        return self.state == "visible"


@dataclass
class Report:
    events: int
    widgets: list
    focus: str  # the focused widget's id, or ""
    size: dict  # window handle -> (width, height)


class ReportError(Exception):
    """The report is not one this harness reads."""


def parse_report(text):
    try:
        data = json.loads(text)
        version = data["version"]
        if version != REPORT_VERSION:
            raise ReportError(f"widget report version {version}, this harness reads {REPORT_VERSION}")
        widgets, size, focus = [], {}, ""
        for window in data["windows"]:
            handle = window["handle"]
            size[handle] = (window["width"], window["height"])
            focus = focus or window["focus"]
            for w in window["widgets"]:
                widgets.append(Widget(handle, w["id"], w["kind"], w["label"], tuple(w["rect"]), tuple(w["point"]),
                                      w["state"], frozenset(w["flags"])))
        return Report(data["events"], widgets, focus, size)
    except (KeyError, TypeError, ValueError) as error:
        raise ReportError(f"unreadable widget report: {error!r}")


@dataclass(frozen=True)
class Rule:
    """A widget the harness must not use: it leaves the program or the machine."""

    reason: str
    flag: str = ""
    labels: tuple = ()  # the label starts with one of these
    platforms: tuple = ()  # empty: every platform

    def matches(self, widget, platform):
        if self.platforms and platform not in self.platforms:
            return False
        if self.flag:
            return self.flag in widget.flags
        return widget.label.startswith(self.labels)


RULES = [
    Rule("closes the window, which ends the program", flag="close"),
    Rule("minimises the window, out of reach of the pointer", flag="minimize"),
    Rule("ends the program", labels=("Quit", "Exit")),
    Rule("starts the system's file manager", labels=("Reveal in ", "Open Containing Folder", "Show in ")),
    Rule("opens a native file dialog, which blocks the program", labels=("Open File…", "Open Folder…", "Save As…"),
         platforms=("windows", "macos")),
]


# The answer to a program that asks, when its window is closed, whether to lose unsaved changes.
# The engine editor names its button after what was asked, which here is closing.
DISCARD_LABELS = ("Discard changes", "Close Without Saving")


def forbidden(widget, platform):
    """Why `widget` is left alone, or None."""
    return next((rule.reason for rule in RULES if rule.matches(widget, platform)), None)


@dataclass
class Action:
    kind: str  # click, context, tab, unfocus, type, scroll, escape or random
    widget: str = ""  # the widget's id
    args: dict = field(default_factory=dict)

    def record(self):
        return {"do": self.kind, "widget": self.widget, **({"args": self.args} if self.args else {})}

    @staticmethod
    def from_record(data):
        return Action(data["do"], data.get("widget", ""), data.get("args", {}))

    def __str__(self):
        parts = [self.widget] if self.widget else []
        parts += [f"{k}={v!r}" for k, v in self.args.items()]
        return f"{self.kind}({', '.join(parts)})"


class Explorer:
    """Visits every widget a program reports, within `budget` actions."""

    def __init__(self, seed, budget, platform):
        self.rng = random.Random(seed)
        self.budget = budget
        self.platform = platform
        self.taken = []  # every Action returned
        self.out_of_time = False
        self.seen = {}  # id -> the last Widget of that id
        self.clicked = set()
        self.context_clicked = set()
        self.keyboard = set()  # ids that had the focus after a Tab
        self.typed = set()
        self.scrolled = set()
        self.opener = {}  # id -> (the id, the click or context click) that first showed it
        self.wanted = ""  # a widget being opened up to, to click once it is on show
        self.scrolls = {}  # scroll container id -> [direction index, what was on show before the last turn]
        self.revisits = Counter()
        self.tabs_without_news = 0
        self.unfocused = False
        self.escaped = set()
        self.current = {}

    # What happened -------------------------------------------------------------------------------

    def observe(self, report):
        self.current = {w.id: w for w in report.widgets}
        last = self.taken[-1] if self.taken else None
        if last and last.kind == "click":
            self.tabs_without_news = 0  # the click moved the focus: Tab goes on from a new place
        opener = (last.widget, last.kind) if last and last.kind in ("click", "context") else None
        for widget in report.widgets:
            if widget.id not in self.seen and opener:
                self.opener[widget.id] = opener
            self.seen[widget.id] = widget
        if last and last.kind == "tab":
            if report.focus and report.focus not in self.keyboard:
                self.keyboard.add(report.focus)
                self.tabs_without_news = 0
                self.unfocused = False
            else:
                self.tabs_without_news += 1

    # What to do ------------------------------------------------------------------------------------

    def next(self, report):
        """The next action, or None when nothing is left to try or the budget is spent."""
        self.observe(report)
        if len(self.taken) >= self.budget:
            return None
        action = None
        if len(self.taken) % RANDOM_EVERY == RANDOM_EVERY - 1:
            action = self.random_action(report)
        action = action or self.chosen_action(report)
        if action:
            self.taken.append(action)
        return action

    def allowed(self, widget):
        return "disabled" not in widget.flags and forbidden(widget, self.platform) is None

    def choose(self, widgets):
        return self.rng.choice(sorted(widgets, key=lambda w: w.id))

    def chosen_action(self, report):
        focused = self.current.get(report.focus)
        if focused and "text" in focused.flags and focused.id not in self.typed and focused.visible and self.allowed(focused):
            return self.type_into(focused)

        if len(self.taken) % TAB_EVERY == TAB_EVERY - 2:
            action = self.tab_action(report)
            if action:
                return action

        shown = [w for w in report.widgets if w.visible and self.allowed(w)]

        fresh = [w for w in shown if "press" in w.flags and w.id not in self.clicked]
        wanted = next((w for w in fresh if w.id == self.wanted), None)
        if wanted:
            return self.click(wanted)

        kept = [w for w in fresh if not w.label.startswith(DESTRUCTIVE)]
        if kept:
            # A tab hides what is on show now, so the rest of the view comes first.
            return self.click(self.choose([w for w in kept if w.kind != "TAB"] or kept))

        menus = [w for w in shown if "context" in w.flags and w.id not in self.context_clicked]
        if menus:
            widget = self.choose(menus)
            self.context_clicked.add(widget.id)
            return Action("context", widget.id)

        texts = [w for w in shown if "text" in w.flags and w.id not in self.typed]
        if texts:
            return self.type_into(self.choose(texts))

        action = self.tab_action(report)
        if action:
            return action

        # A menu's destructive rows before the menu is closed; a pane's only after its scroll areas.
        in_popup = [w for w in fresh if "/popup/" in w.id]
        if in_popup:
            return self.click(self.choose(in_popup))

        popup = tuple(sorted(w.id for w in report.widgets if "/popup/" in w.id))
        if popup and popup not in self.escaped:
            self.escaped.add(popup)
            return Action("escape")

        return self.scroll_action(report) or (self.click(self.choose(fresh)) if fresh else self.revisit_action())

    def click(self, widget):
        self.clicked.add(widget.id)
        return Action("click", widget.id)

    def tab_action(self, report):
        """A step of the keyboard walk, while some focusable widget has not had the focus."""
        focusable = [w for w in report.widgets if "focus" in w.flags]
        if not any(self.allowed(w) and w.id not in self.keyboard and w.state != "covered" for w in focusable):
            return None
        if self.tabs_without_news <= len(focusable):
            return Action("tab")
        if not self.unfocused:
            # A widget that keeps Tab (a text editor) holds the walk: take the focus away from it once.
            self.unfocused = True
            self.tabs_without_news = 0
            return Action("unfocus")
        return None

    def type_into(self, widget):
        self.typed.add(widget.id)
        text = self.rng.choice(TEXTS)
        return Action("type", widget.id, {"text": text, "enter": self.rng.random() < 0.5})

    def unvisited(self):
        return [i for i, w in self.seen.items() if "press" in w.flags and i not in self.clicked and self.allowed(w)]

    def scroll_action(self, report):
        """Turn a scroll area's wheel while that changes what is on show: down to its end, then up."""
        on_show = frozenset(w.id for w in report.widgets if w.visible)
        for widget in sorted((w for w in report.widgets if w.visible and "scroll" in w.flags), key=lambda w: w.id):
            state = self.scrolls.setdefault(widget.id, [0, None])
            if state[1] == on_show:
                state[0] += 1
            if state[0] >= 2:
                continue
            state[1] = on_show
            self.scrolled.add(widget.id)
            return Action("scroll", widget.id, {"dy": -3 if state[0] == 0 else 3})
        return None

    def revisit_action(self):
        """Open again what showed a widget not yet clicked: a menu closes when one of its rows is used."""
        for target in sorted(self.unvisited()):
            if self.revisits[target] >= 2:
                continue
            step = target
            trail = set()
            while step in self.opener and step not in trail:
                trail.add(step)
                step, kind = self.opener[step]
                widget = self.current.get(step)
                if widget and widget.visible and self.allowed(widget):
                    self.revisits[target] += 1
                    self.wanted = target
                    return Action(kind, step)
            self.revisits[target] = 2
        return None

    # Random input ----------------------------------------------------------------------------------

    def random_action(self, report):
        if not report.size:
            return None
        handle, (width, height) = next(iter(report.size.items()))
        step = random_step(self.rng, self.rng.choice(RANDOM_KINDS))
        off_limits = [w for w in report.widgets if w.window == handle and w.visible and forbidden(w, self.platform)]

        def hits(x, y):
            px, py = x * width, y * height
            return any(r[0] - 2 <= px <= r[0] + r[2] + 2 and r[1] - 2 <= py <= r[1] + r[3] + 2
                       for r in (w.rect for w in off_limits))

        points = [(step.args[x], step.args[y]) for x, y in (("x", "y"), ("x2", "y2")) if x in step.args]
        if step.kind in ("click", "drag") and any(hits(x, y) for x, y in points):
            return None
        # Enter or Space would use a widget that is left alone, if it has the focus or an open menu holds it.
        if step.kind == "key" and step.args["name"] in ACTIVATING:
            focused = self.current.get(report.focus)
            in_menu = any("/popup/" in w.id for w in off_limits)
            if in_menu or (focused and forbidden(focused, self.platform)):
                return None
        # Alt+Space opens the system's window menu on Windows, which holds the program until the menu is closed.
        if self.platform == "windows" and step.args.get("name") == "space" and "alt" in step.args.get("modifiers", ""):
            return None
        return Action("random", args={"kind": step.kind, **step.args})

    # What was covered ------------------------------------------------------------------------------

    def visited(self, widget_id):
        widget = self.seen[widget_id]
        if "press" in widget.flags:
            return widget_id in self.clicked
        if "focus" in widget.flags:
            return widget_id in self.keyboard
        return widget_id in self.scrolled

    def ran_out_of_time(self):
        """The run stopped at its time limit, with widgets still to visit."""
        self.out_of_time = True

    def skipped(self):
        """id -> why, for every widget seen and not visited."""
        reasons = {}
        for widget_id, widget in self.seen.items():
            reason = forbidden(widget, self.platform)
            if not reason and "disabled" in widget.flags:
                reason = "disabled"
            if not reason and not self.visited(widget_id):
                if len(self.taken) >= self.budget:
                    reason = "the action budget was spent"
                elif self.out_of_time:
                    reason = "not reached before the time limit"
                elif widget.state != "visible":
                    reason = f"never reachable ({widget.state})"
                elif "press" not in widget.flags and "focus" in widget.flags:
                    reason = "Tab did not reach it"
                elif "press" not in widget.flags:
                    reason = "nothing to scroll"
                else:
                    reason = "gone before it could be clicked"
            if reason:
                reasons[widget_id] = reason
        return reasons

    def coverage(self):
        skipped = self.skipped()
        return {"seen": len(self.seen), "clicked": len(self.clicked), "keyboard": len(self.keyboard),
                "typed": len(self.typed), "scrolled": len(self.scrolled), "skipped": len(skipped),
                "actions": len(self.taken), "reasons": dict(sorted(Counter(skipped.values()).items()))}

    def summary(self):
        c = self.coverage()
        lines = [f"widgets: {c['seen']} seen, {c['clicked']} clicked, {c['keyboard']} focused by keyboard, "
                 f"{c['typed']} typed into, {c['scrolled']} scrolled, {c['skipped']} skipped "
                 f"({c['actions']} of {self.budget} actions)"]
        lines += [f"  skipped {count}: {reason}" for reason, count in c["reasons"].items()]
        return "\n".join(lines)


def random_plan_step(action):
    """The `plan.Step` of a random action."""
    args = dict(action.args)
    return Step(args.pop("kind"), args)
