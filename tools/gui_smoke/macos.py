"""The macOS driver: CGEvent posted to the HID event tap, so AppKit sees the events of a real mouse and keyboard.

Events posted this way go wherever a person's would, so the driver only presses a button over the
program under test, only types while that program is frontmost, and leaves out the system's own
shortcuts: a random plan on a small screen would otherwise reach the Apple menu or another program.

The process that runs it needs the Accessibility permission (System Settings > Privacy & Security),
and the session must be logged in with the screen unlocked. Windows are found with
`CGWindowListCopyWindowInfo` (no Screen Recording permission is needed for window bounds). Standard
library only (ctypes). A window that stops answering is not detected here: AppKit has no public call
for it, so the runner relies on the process exiting.
"""

import ctypes
import ctypes.util
import subprocess
import time
from pathlib import Path

import crash

from desktop import Desktop, Failure
from plan import FRAME_SPOTS

cg = ctypes.CDLL(ctypes.util.find_library("CoreGraphics"))
cf = ctypes.CDLL(ctypes.util.find_library("CoreFoundation"))
app_services = ctypes.CDLL(ctypes.util.find_library("ApplicationServices"))

cf.CFStringCreateWithCString.restype = ctypes.c_void_p
cf.CFStringCreateWithCString.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_uint32]
cf.CFStringGetCString.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_long, ctypes.c_uint32]
cf.CFStringGetCString.restype = ctypes.c_bool
cf.CFArrayGetCount.argtypes = [ctypes.c_void_p]
cf.CFArrayGetCount.restype = ctypes.c_long
cf.CFArrayGetValueAtIndex.argtypes = [ctypes.c_void_p, ctypes.c_long]
cf.CFArrayGetValueAtIndex.restype = ctypes.c_void_p
cf.CFDictionaryGetValue.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
cf.CFDictionaryGetValue.restype = ctypes.c_void_p
cf.CFNumberGetValue.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p]
cf.CFRelease.argtypes = [ctypes.c_void_p]


REPORTS = Path.home() / "Library/Logs/DiagnosticReports"
REPORT_WAIT = 60  # seconds


class CGPoint(ctypes.Structure):
    # Passed by value. A `c_double * 2` argument would be passed as a pointer to it.
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]


cg.CGWindowListCopyWindowInfo.restype = ctypes.c_void_p
cg.CGWindowListCopyWindowInfo.argtypes = [ctypes.c_uint32, ctypes.c_uint32]
cg.CGEventCreateMouseEvent.restype = ctypes.c_void_p
cg.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, CGPoint, ctypes.c_uint32]
cg.CGEventCreateKeyboardEvent.restype = ctypes.c_void_p
cg.CGEventCreateKeyboardEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_bool]
# Not `CGEventCreateScrollWheelEvent`, which is variadic and takes the second wheel on the stack on arm64.
cg.CGEventCreateScrollWheelEvent2.restype = ctypes.c_void_p
cg.CGEventCreateScrollWheelEvent2.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint32] + [ctypes.c_int32] * 3
cg.CGEventKeyboardSetUnicodeString.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_uint16)]
cg.CGEventSetFlags.argtypes = [ctypes.c_void_p, ctypes.c_uint64]
cg.CGEventSetIntegerValueField.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_int64]
cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
cg.CGMainDisplayID.restype = ctypes.c_uint32
cg.CGDisplayPixelsWide.argtypes = [ctypes.c_uint32]
cg.CGDisplayPixelsWide.restype = ctypes.c_size_t
cg.CGDisplayPixelsHigh.argtypes = [ctypes.c_uint32]
cg.CGDisplayPixelsHigh.restype = ctypes.c_size_t
app_services.AXIsProcessTrusted.restype = ctypes.c_bool

K_UTF8 = 0x08000100
ON_SCREEN_ONLY, EXCLUDE_DESKTOP = 1, 16
HID_TAP = 0
NUMBER_INT, NUMBER_DOUBLE = 3, 13
MOUSE = {"left": (1, 2, 6, 0), "right": (3, 4, 7, 1), "middle": (25, 26, 27, 2)}  # down, up, dragged, button
MOUSE_MOVED = 5
CLICK_STATE, SCROLL_UNIT_LINE = 1, 1
DOUBLE_CLICK = 0.5  # seconds within which a press at the same point counts as the next click
FLAGS = {"shift": 0x20000, "ctrl": 0x40000, "alt": 0x80000, "cmd": 0x100000}
TITLE_BAR = 28  # points a system title bar takes at the top of a window's bounds
# Unchanged reads, 50 ms apart, after which a moving window has stopped.
SETTLED_READS = 5
MENU_BAR = 30  # points at the top of the screen that belong to the menu bar
PROGRAM_LAYERS = (0, 8)  # ordinary windows and modal panels; menus and the Dock are other layers
EDGE = 5  # points outside a window where its resize border still takes a press
TRAFFIC_LIGHTS = 76  # points from a window's left that its close, minimise and zoom buttons take
# Ctrl with these switches spaces, opens Mission Control or changes the input source.
SYSTEM_WITH_CTRL = ("left", "right", "up", "down", "space")

KEY_CODES = {
    "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9, "b": 11, "q": 12, "w": 13,
    "e": 14, "r": 15, "y": 16, "t": 17, "1": 18, "2": 19, "3": 20, "4": 21, "6": 22, "5": 23, "=": 24, "9": 25,
    "7": 26, "-": 27, "8": 28, "0": 29, "]": 30, "o": 31, "u": 32, "[": 33, "i": 34, "p": 35, "enter": 36,
    "l": 37, "j": 38, "k": 40, "/": 44, "n": 45, "m": 46, ",": 43, ".": 47, "tab": 48, "space": 49,
    "backspace": 51, "escape": 53, "delete": 117, "left": 123, "right": 124, "down": 125, "up": 126,
    "home": 115, "end": 119, "pageup": 116, "pagedown": 121, "f4": 118,
    "shift": 56, "ctrl": 59, "alt": 58, "cmd": 55,
}


def key_string(text):
    return ctypes.c_void_p(cf.CFStringCreateWithCString(None, text.encode(), K_UTF8))


def dict_number(dictionary, name, kind=NUMBER_INT):
    value = cf.CFDictionaryGetValue(dictionary, key_string(name))
    if not value:
        return None
    out = ctypes.c_double() if kind == NUMBER_DOUBLE else ctypes.c_int64()
    cf.CFNumberGetValue(value, 4 if kind == NUMBER_INT else 6, ctypes.byref(out))
    return out.value


def dict_text(dictionary, name):
    value = cf.CFDictionaryGetValue(dictionary, key_string(name))
    out = ctypes.create_string_buffer(256)
    if not value or not cf.CFStringGetCString(value, out, len(out), K_UTF8):
        return "?"
    return out.value.decode("utf-8", "replace")


def call_graph(report):
    """The part of a `sample` report that shows each thread's calls, or all of a report without one."""
    start = report.find("Call graph:")
    if start < 0:
        return report.strip()
    end = report.find("Total number in stack", start)
    lines = report[start:end if end > 0 else None].strip().splitlines()
    return "\n".join(lines[:120])


class MacDesktop(Desktop):
    name = "macos"

    def __init__(self):
        if not app_services.AXIsProcessTrusted():
            raise SystemExit("gui_smoke: this process needs the Accessibility permission to post input "
                             "(System Settings > Privacy & Security > Accessibility)")
        self.flags = 0
        self.position = (0.0, 0.0)
        self.down = None
        self.pressed = None  # the last press: (button, point, time)
        self.clicks = 1
        self.target = None  # the pid of the program under test
        self.held = set()  # keys and buttons whose press was let through
        self.sizes = {}  # window number -> the content size the program reports
        self.dock = self.dock_place()

    def dock_place(self):
        """Where the Dock's bar is: `(left, top, width, height)`. Its window covers the screen, so the list of windows
        does not say."""
        script = 'tell application "System Events" to tell process "Dock" to get {position, size} of list 1'
        found = subprocess.run(["osascript", "-e", script], capture_output=True, text=True, encoding="utf-8", timeout=30)
        try:
            left, top, width, height = (float(part) for part in found.stdout.split(","))
        except ValueError:
            raise SystemExit(f"gui_smoke: the Dock did not say where it is: {found.stdout}{found.stderr}")
        return left, top, width, height

    def on_screen(self):
        """`(number, pid, layer, bounds)` of the windows on screen, front to back."""
        info = cg.CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | EXCLUDE_DESKTOP, 0)
        found = []
        for index in range(cf.CFArrayGetCount(info)):
            entry = cf.CFArrayGetValueAtIndex(info, index)
            bounds = cf.CFDictionaryGetValue(entry, key_string("kCGWindowBounds"))
            box = tuple(dict_number(bounds, key, NUMBER_DOUBLE) for key in ("X", "Y", "Width", "Height"))
            found.append((int(dict_number(entry, "kCGWindowNumber")), dict_number(entry, "kCGWindowOwnerPID"),
                          dict_number(entry, "kCGWindowLayer"), box))
        cf.CFRelease(info)
        return found

    def over_target(self):
        """Whether the pointer is over the program under test: its window or dialog is the frontmost one there."""
        x, y = self.position
        if y < MENU_BAR:
            return False
        left, top, width, height = self.dock
        if left <= x < left + width and top <= y < top + height:
            return False
        for _, pid, layer, (left, top, width, height) in self.on_screen():
            edge = EDGE if pid == self.target else 0
            if layer in PROGRAM_LAYERS and left - edge <= x < left + width + edge and top - edge <= y < top + height + edge:
                return pid == self.target
        return False

    def pointer_report(self):
        """Where the pointer is, the screen's size and the windows under it, front to back: why a press was kept back."""
        x, y = self.position
        width, height = self.screen_size()
        under = [f"pid {pid:.0f} layer {layer:.0f} at {left:.0f},{top:.0f} {w:.0f}x{h:.0f}"
                 for _, pid, layer, (left, top, w, h) in self.on_screen()
                 if left <= x < left + w and top <= y < top + h]
        own = [f"{left:.0f},{top:.0f} {w:.0f}x{h:.0f}"
               for _, pid, _, (left, top, w, h) in self.on_screen() if pid == self.target]
        return (f"pointer {x:.0f},{y:.0f} on a screen {width}x{height}; the program (pid {self.target}) has windows at "
                f"{own or 'none'}; under the pointer: {under or 'nothing'}")

    def target_in_front(self):
        """Whether the keyboard goes to the program under test: the frontmost window or dialog is its own."""
        return next((pid for _, pid, layer, _ in self.on_screen() if layer in PROGRAM_LAYERS), None) == self.target

    def front_report(self):
        """The programs whose windows are in front of those of the program under test: why a key was kept back."""
        info = cg.CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | EXCLUDE_DESKTOP, 0)
        found = []
        for index in range(cf.CFArrayGetCount(info)):
            entry = cf.CFArrayGetValueAtIndex(info, index)
            pid, layer = dict_number(entry, "kCGWindowOwnerPID"), dict_number(entry, "kCGWindowLayer")
            if pid == self.target:
                break
            if layer in PROGRAM_LAYERS:
                found.append(f"{dict_text(entry, 'kCGWindowOwnerName')} (pid {pid}, layer {layer})")
        cf.CFRelease(info)
        return "in front of it: " + (", ".join(found) or "nothing")

    def let_through(self, held, down, allowed):
        """A press goes through when `allowed`; a release only when its press did."""
        if down:
            if allowed:
                self.held.add(held)
                return True
            print(f"macos: not sent, the program under test would not receive it: {held}")
            return False
        if held in self.held:
            self.held.discard(held)
            return True
        return False

    def windows_of(self, pid):
        return sorted((number, owner) for number, owner, layer, (_, _, width, height) in self.on_screen()
                      if owner == pid and layer in PROGRAM_LAYERS and width > 8 and height > 8)

    def bounds(self, window):
        info = cg.CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | EXCLUDE_DESKTOP, 0)
        try:
            for index in range(cf.CFArrayGetCount(info)):
                entry = cf.CFArrayGetValueAtIndex(info, index)
                if dict_number(entry, "kCGWindowNumber") == window[0]:
                    bounds = cf.CFDictionaryGetValue(entry, key_string("kCGWindowBounds"))
                    return tuple(dict_number(bounds, key, NUMBER_DOUBLE) for key in ("X", "Y", "Width", "Height"))
        finally:
            cf.CFRelease(info)
        return (0, 0, 1, 1)

    def report_handle(self, window):
        return window[0]

    def content_sizes(self, sizes):
        self.sizes = dict(sizes)

    def client_rect(self, window):
        # A program that draws its own title bar covers the whole window, one with the system's does not: in both, its
        # content ends at the window's bottom. A window the program does not report has the system's.
        x, y, w, h = self.bounds(window)
        _, height = self.sizes.get(window[0], (w, h - TITLE_BAR))
        return round(x), round(y + h - height), round(w), max(round(height), 1)

    def clear_of_buttons(self, window, x, y):
        # Only a program's own title bar has the close button over its content.
        left, top, _, _ = self.bounds(window)
        if y < top + TITLE_BAR and x < left + TRAFFIC_LIGHTS:
            x = round(left + TRAFFIC_LIGHTS)
        return x, y

    def responsive(self, window, timeout):
        return any(w == window for w in self.windows_of(window[1]))

    def describe(self, window):
        """Whether input can reach the window's program, and what each of its threads is doing (from `sample`)."""
        reach = (f"in front: {'yes' if self.target_in_front() else 'no'}; "
                 f"under the pointer: {'yes' if self.over_target() else 'no'}")
        try:
            sample = subprocess.run(["sample", str(window[1]), "1", "-mayDie"], capture_output=True, text=True, encoding="utf-8", timeout=30)
        except subprocess.TimeoutExpired:
            return reach + "\n(no thread report: `sample` did not finish)"
        return reach + "\n" + call_graph(sample.stdout or sample.stderr)

    def crash_report(self, pid, folder):
        notes = []
        deadline = time.monotonic() + REPORT_WAIT
        found = None
        # ReportCrash writes the report some seconds after the process is gone.
        while found is None and time.monotonic() < deadline:
            time.sleep(1)
            for path in REPORTS.glob("*.ips"):
                text = path.read_text(encoding="utf-8", errors="replace")
                found = crash.summary(text, pid)
                if found:
                    (folder / "crash.ips").write_text(text, encoding="utf-8")
                    break
        notes.append(found or f"no crash report in {REPORTS} after {REPORT_WAIT} s")
        # AppKit and Metal say why they stopped a program in the system log, not on its standard error.
        try:
            log = subprocess.run(["log", "show", "--last", "5m", "--style", "compact", "--predicate", f"processID == {pid}"],
                                 capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=120)
            (folder / "system.log").write_text(log.stdout or log.stderr, encoding="utf-8")
            notes.append("system log:\n" + "\n".join((log.stdout or log.stderr).splitlines()[-12:]))
        except subprocess.TimeoutExpired:
            notes.append("system log: `log show` did not finish")
        return "\n".join(notes)

    def focus(self, window):
        self.target = window[1]
        script = f'tell application "System Events" to set frontmost of (first process whose unix id is {window[1]}) to true'
        subprocess.run(["osascript", "-e", script], capture_output=True, timeout=10)

    def lose_focus(self, window):
        subprocess.run(["osascript", "-e", 'tell application "Finder" to activate'], capture_output=True, timeout=10)
        time.sleep(0.4)
        self.focus(window)

    def screen_size(self):
        display = cg.CGMainDisplayID()
        return cg.CGDisplayPixelsWide(display), cg.CGDisplayPixelsHigh(display)

    def post(self, event):
        cg.CGEventSetFlags(event, self.flags)
        cg.CGEventPost(HID_TAP, event)
        cf.CFRelease(event)

    def move(self, x, y):
        width, height = self.screen_size()
        self.position = (float(min(max(x, 0), width - 1)), float(min(max(y, 0), height - 1)))
        kind = MOUSE[self.down][2] if self.down else MOUSE_MOVED
        self.post(cg.CGEventCreateMouseEvent(None, kind, CGPoint(*self.position), MOUSE[self.down or "left"][3]))

    def button(self, name, down):
        if not self.let_through(name, down, down and self.over_target()):
            if down:
                print(f"macos: {self.pointer_report()}")
            return False
        kind = MOUSE[name][0 if down else 1]
        event = cg.CGEventCreateMouseEvent(None, kind, CGPoint(*self.position), MOUSE[name][3])
        # AppKit reads how many clicks this is from the event; it does not count posted events itself.
        if down:
            now = time.monotonic()
            again = self.pressed and self.pressed[:2] == (name, self.position) and now - self.pressed[2] <= DOUBLE_CLICK
            self.clicks = self.clicks + 1 if again else 1
            self.pressed = name, self.position, now
        cg.CGEventSetIntegerValueField(event, CLICK_STATE, self.clicks)
        self.down = name if down else None
        self.post(event)

    def wheel(self, dx, dy):
        if not self.over_target():
            return
        self.post(cg.CGEventCreateScrollWheelEvent2(None, SCROLL_UNIT_LINE, 2, dy, dx, 0))

    def key(self, name, down):
        system = self.flags & FLAGS["ctrl"] and name in SYSTEM_WITH_CTRL
        if not self.let_through(name, down, down and not system and self.target_in_front()):
            if down:
                print(f"macos: {self.front_report()}")
            return
        if name in FLAGS:
            self.flags = self.flags | FLAGS[name] if down else self.flags & ~FLAGS[name]
        self.post(cg.CGEventCreateKeyboardEvent(None, KEY_CODES[name], down))

    def text(self, text):
        if not self.target_in_front():
            print(f"macos: text not sent; {self.front_report()}")
            return
        units = text.encode("utf-16-le")
        codes = (ctypes.c_uint16 * (len(units) // 2)).from_buffer_copy(units)
        for pair in (True, False):
            event = cg.CGEventCreateKeyboardEvent(None, 0, pair)
            cg.CGEventKeyboardSetUnicodeString(event, len(codes), codes)
            self.post(event)

    def title_point(self, window, fraction):
        """A point of the title bar, about `fraction` of the way across, that is not on one of the window's buttons.
        A window too narrow to have one is widened first."""
        x, y, w, h = self.bounds(window)
        if w < TRAFFIC_LIGHTS * 2:
            self.resize(window, TRAFFIC_LIGHTS * 3, h)
            for _ in range(100):  # the window server applies the size later
                x, y, w, h = self.bounds(window)
                if w >= TRAFFIC_LIGHTS * 2:
                    break
                time.sleep(0.05)
        return round(x + min(max(w * fraction, TRAFFIC_LIGHTS), w - EDGE)), round(y + TITLE_BAR / 2)

    def frame_point(self, window, spot):
        if spot in ("title", "title_left"):
            return self.title_point(window, FRAME_SPOTS[spot][0])
        return super().frame_point(window, spot)

    def maximize(self, window):
        self.move(*self.title_point(window, 0.5))
        for _ in range(2):  # a double click on the title bar zooms the window
            self.button("left", True)
            self.button("left", False)

    def minimize(self, window):
        self.focus(window)
        self.key("cmd", True)
        self.key("m", True)
        self.key("m", False)
        self.key("cmd", False)

    def restore(self, window):
        self.focus(window)

    def resize(self, window, width, height):
        x, y, w, h = self.bounds(window)
        self.move(x + w - 2, y + h - 2)
        self.button("left", True)
        self.move(x + width, y + height)
        self.button("left", False)

    def shift(self, window, dx, dy):
        x, y, _, _ = self.bounds(window)
        script = (f'tell application "System Events" to tell (first process whose unix id is {window[1]}) to set position '
                  f'of (first window whose position is {{{round(x)}, {round(y)}}}) to {{{round(x + dx)}, {round(y + dy)}}}')
        moved = subprocess.run(["osascript", "-e", script], capture_output=True, text=True, encoding="utf-8", timeout=30)
        if moved.returncode != 0:
            raise Failure(f"the window at {x:.0f},{y:.0f} could not be moved: {moved.stderr.strip()}")

    def bring_close_button_on_screen(self, window):
        """A resize can leave the window's left end past the screen's edge: drag it back by the title bar."""
        x, y, w, _ = self.bounds(window)
        width = self.screen_size()[0]
        if 0 <= x and x + 14 < width:
            return
        grab = round((max(x, 0) + min(x + w, width)) / 2)
        title = round(y + TITLE_BAR / 2)
        self.drag((grab, title), (round(grab + 40 - x), title))
        # The window server applies the move later and over several steps, so the button is where the
        # window stops, not where it is first on the screen.
        last, still = None, 0
        for _ in range(100):
            x, y, w, h = self.bounds(window)
            still = still + 1 if (x, y) == last else 0
            last = x, y
            if 0 <= x and x + 14 < width and still >= SETTLED_READS:
                return
            time.sleep(0.05)
        raise Failure(f"the close button is still off the screen after a drag by the title bar: the window is at "
                      f"x {x:.0f}, y {y:.0f}, {w:.0f} by {h:.0f} on a screen {width} wide")

    def request_close(self, window):
        # The close button: every titled window has one, while Cmd+Q needs an application menu.
        self.focus(window)
        self.bring_close_button_on_screen(window)
        x, y, _, _ = self.bounds(window)
        self.move(x + 14, y + TITLE_BAR / 2)
        self.button("left", True)
        self.button("left", False)

    def force_close(self, window):
        subprocess.run(["kill", "-TERM", str(window[1])], capture_output=True)

    def dismiss(self, window):
        self.focus(window)
        self.key("escape", True)
        self.key("escape", False)
