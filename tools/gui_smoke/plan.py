"""The seeded input plan every platform driver executes.

A plan is a list of `Step`s that mention places as fractions of the window, so the same seed gives the
same plan on every OS and at every window size. Fractions outside 0..1 land beyond the client area:
on the border, the title bar or the desktop.
"""

import random
from dataclasses import dataclass, field

# Keys that are safe to press at random: none opens a native dialog or ends a program on its own.
# Escape is left out because games quit on it.
SAFE_KEYS = [
    "a", "b", "e", "j", "k", "p", "x", "z", "space", "enter", "tab", "backspace", "delete",
    "left", "right", "up", "down", "home", "end", "pageup", "pagedown",
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "=", "[", "]", ",", ".", "/",
]

# Modifiers combined with a safe key. Ctrl+O, Ctrl+N and Ctrl+S are left out: they open file dialogs.
MODIFIERS = ["ctrl", "shift", "alt", "ctrl+shift", "shift+alt"]

# Text with each width of UTF-8 and UTF-16 (a surrogate pair), combining marks, right-to-left text,
# wide characters and a tab a program must not choke on.
TEXTS = [
    "hello world",
    "café naïve über",
    "日本語のテキスト",
    "안녕하세요",
    "مرحبا שלום",
    "é ä नमस्ते",
    "\U0001f600\U0001f680 \U0001d11e \U00020bb7",
    "tab\there",
    "x" * 300,
]

# What an input method sends: the text it composes and what it commits.
COMPOSITIONS = [
    ("にほん", "日本"),
    ("しん", "新"),
    ("ㅂㅡ", "밥"),
    ("ni hao", "你好"),
]

BUTTONS = ["left", "right", "middle"]

# Where on the window frame a pointer goes, as (x, y) fractions of the client area.
FRAME_SPOTS = {
    "title": (0.5, -0.02),
    "title_left": (0.1, -0.02),
    "left_edge": (-0.003, 0.5),
    "right_edge": (1.003, 0.5),
    "bottom_edge": (0.5, 1.003),
    "top_edge": (0.5, -0.045),
    "bottom_right": (1.003, 1.003),
    "top_left": (-0.003, -0.045),
}

# The steps a small plan leaves out: the ones that make a window larger, and minimising, after which the engine's
# games on a software GPU stop answering for minutes.
SIZE_GROWING = {"maximize", "minimize"}

# What each action kind weighs among the random steps.
WEIGHTS = [
    ("move", 14), ("click", 10), ("double", 3), ("drag", 6), ("wheel", 6), ("key", 10), ("combo", 6),
    ("text", 5), ("compose", 2), ("frame_move", 4), ("maximize", 1), ("minimize", 1),
    ("resize", 2), ("drag_resize", 2), ("title_drag", 1), ("focus_loss", 1), ("hold", 2), ("idle", 3),
]


@dataclass
class Step:
    kind: str
    args: dict = field(default_factory=dict)

    def __str__(self):
        shown = ", ".join(f"{k}={v!r}" for k, v in self.args.items())
        return f"{self.kind}({shown})"


# Every window operation once, in the order a user might meet them: maximise, minimise, resize by size and by
# dragging an edge, move the window and lose the focus. The random steps repeat them in any order.
WINDOW_TOUR = [
    Step("maximize"),
    Step("minimize"),
    Step("resize", {"width": 480, "height": 360}),
    Step("drag_resize", {"spot": "right_edge", "dx": 60, "dy": 0}),
    Step("drag_resize", {"spot": "bottom_right", "dx": -40, "dy": -30}),
    Step("title_drag", {"dx": 30, "dy": 20}),
    Step("focus_loss"),
]

def shrunk(step):
    """The tour's step with a drag that only makes the window smaller."""
    if step.kind == "drag_resize" and step.args["dx"] > 0:
        return Step("drag_resize", {**step.args, "dx": -step.args["dx"]})
    return step


def grid_points(columns, rows):
    """Cell centres of a `columns` by `rows` grid over the client area, as fractions."""
    return [((c + 0.5) / columns, (r + 0.5) / rows) for r in range(rows) for c in range(columns)]


def make_plan(seed, budget, grid=(6, 4), small=False):
    """The steps of one run: a pointer sweep, a click in every grid cell, a visit to each part of the
    frame, `budget` random steps and a restore and a close. The same `seed` and `budget` always give the same plan.

    `small` is for a program that draws a frame in seconds on a software GPU: its window is never
    maximised, minimised or made larger than 640 by 480, since each frame would take minutes."""
    rng = random.Random(seed)
    steps = [Step("settle")]
    points = grid_points(*grid)
    for x, y in points:
        steps.append(Step("move", {"x": x, "y": y}))
    for x, y in points:
        steps.append(Step("click", {"x": x, "y": y, "button": "left", "count": 1}))
    for name in FRAME_SPOTS:
        steps.append(Step("frame_move", {"spot": name}))
    steps.append(Step("move", {"x": -0.3, "y": 0.5}))
    steps.append(Step("move", {"x": 0.5, "y": 0.5}))
    steps += [s if not small else shrunk(s) for s in WINDOW_TOUR if not (small and s.kind in SIZE_GROWING)]
    weights = [(k, w) for k, w in WEIGHTS if not (small and k in SIZE_GROWING)]
    kinds = [k for k, _ in weights]
    odds = [w for _, w in weights]
    for _ in range(budget):
        steps.append(random_step(rng, rng.choices(kinds, odds)[0], small))
    steps.append(Step("restore"))
    steps.append(Step("close"))
    return steps


def at(rng, margin=0.08):
    """A point mostly inside the client area, sometimes just outside it."""
    return {"x": rng.uniform(-margin, 1 + margin), "y": rng.uniform(-margin, 1 + margin)}


def inside(rng):
    """A point in the client area. Presses start here: just outside it are the title bar's buttons, and a press on
    the close button ends the program."""
    return {"x": rng.uniform(0.0, 1.0), "y": rng.uniform(0.0, 1.0)}


def random_step(rng, kind, small=False):
    """One random step of `kind`; `small` keeps the window small."""
    if kind == "move":
        return Step("move", at(rng))
    if kind == "click":
        return Step("click", {**inside(rng), "button": rng.choice(BUTTONS), "count": 1})
    if kind == "double":
        return Step("click", {**inside(rng), "button": rng.choice(BUTTONS), "count": rng.choice([2, 3])})
    if kind == "drag":
        a, b = inside(rng), at(rng)
        return Step("drag", {"x": a["x"], "y": a["y"], "x2": b["x"], "y2": b["y"], "button": rng.choice(BUTTONS)})
    if kind == "wheel":
        return Step("wheel", {**at(rng), "dy": rng.choice([-3, -1, 1, 2, 5]), "dx": rng.choice([0, 0, 0, -1, 2])})
    if kind == "key":
        return Step("key", {"name": rng.choice(SAFE_KEYS)})
    if kind == "combo":
        return Step("key", {"name": rng.choice(SAFE_KEYS), "modifiers": rng.choice(MODIFIERS)})
    if kind == "text":
        return Step("text", {"text": rng.choice(TEXTS)})
    if kind == "compose":
        composing, result = rng.choice(COMPOSITIONS)
        return Step("compose", {"composing": composing, "result": result})
    if kind == "frame_move":
        return Step("frame_move", {"spot": rng.choice(sorted(FRAME_SPOTS))})
    if kind == "resize":
        if small:
            return Step("resize", {"width": rng.randint(160, 640), "height": rng.randint(120, 480)})
        return Step("resize", {"width": rng.randint(160, 1500), "height": rng.randint(120, 1000)})
    if kind == "drag_resize":
        spot = rng.choice(["right_edge", "bottom_edge", "bottom_right", "left_edge", "top_left"])
        if small:
            return Step("drag_resize", {"spot": spot, "dx": rng.randint(-60, 0) if "left" not in spot else rng.randint(0, 60),
                                        "dy": rng.randint(-60, 0) if "top" not in spot else rng.randint(0, 60)})
        return Step("drag_resize", {"spot": spot, "dx": rng.randint(-200, 240), "dy": rng.randint(-160, 200)})
    if kind == "title_drag":
        return Step("title_drag", {"dx": rng.randint(-120, 120), "dy": rng.randint(-80, 80)})
    if kind == "hold":
        return Step("hold", {**inside(rng), "button": rng.choice(BUTTONS), "ms": rng.choice([100, 300, 700])})
    if kind == "idle":
        return Step("idle", {"ms": rng.choice([50, 150, 400])})
    return Step(kind)
