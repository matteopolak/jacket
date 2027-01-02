"""What a platform driver offers the runner: windows of a process, and real input.

Each driver (`win32.py`, `macos.py`, `x11.py`) sends input through the operating system's own
queue, so the program sees what a person at the keyboard and mouse would cause. Drivers are
imported by `gui_smoke.py` only on their own OS.
"""

import os
import signal
import time

from plan import FRAME_SPOTS


class Failure(Exception):
    """A run that did not pass: the message says why."""


class Desktop:
    """The operations of a driver. A window is whatever value `windows_of` returns for it."""

    name = "?"

    def __init__(self):
        self.held = set()  # keys and buttons whose press was let through

    def let_through(self, held, down, allowed):
        """A press goes through when `allowed`; a release only when its press did."""
        if down:
            if allowed:
                self.held.add(held)
                return True
            print(f"{self.name}: not sent, the program under test would not receive it: {held}")
            return False
        if held in self.held:
            self.held.discard(held)
            return True
        return False

    def windows_of(self, pid):
        """The visible top-level windows owned by process `pid`, oldest first."""
        raise NotImplementedError

    def client_rect(self, window):
        """The drawable area of `window` in screen pixels, as `(x, y, width, height)`."""
        raise NotImplementedError

    def report_handle(self, window):
        """The handle the program's widget report gives `window`."""
        return window

    def content_sizes(self, sizes):
        """The `(width, height)` the program last reported for each window, by handle. A driver whose system does not
        say where a window's content starts works it out from these."""

    def clear_of_buttons(self, window, x, y):
        """`(x, y)`, a point of `window`'s content, moved off any button of the system's frame that lies over it."""
        return x, y

    def frame_point(self, window, spot):
        """A screen point on the part of the frame named by `spot` (a key of `FRAME_SPOTS`)."""
        x, y, w, h = self.client_rect(window)
        fx, fy = FRAME_SPOTS[spot]
        return round(x + fx * w), round(y + fy * h)

    def responsive(self, window, timeout):
        """False when the window's message loop does not answer within `timeout` seconds."""
        raise NotImplementedError

    def focus(self, window):
        """Bring `window` to the front with the keyboard focus."""
        raise NotImplementedError

    def lose_focus(self, window):
        """Give the focus to something else, then take it back."""
        raise NotImplementedError

    def move(self, x, y):
        raise NotImplementedError

    def button(self, name, down):
        """Press (`down`) or release the `left`, `right` or `middle` button at the pointer. False when the driver
        keeps it back, because the program under test would not receive it."""
        raise NotImplementedError

    def drag(self, start, end):
        """Drag with the left button from `start` to `end`. A window system moves or resizes a window by what it
        sees of the pointer on the way, so the pointer goes there in steps: one jump can leave the window where it is."""
        (x, y), (x2, y2) = start, end
        self.move(x, y)
        self.button("left", True)
        for i in range(1, 9):
            self.move(x + (x2 - x) * i // 8, y + (y2 - y) * i // 8)
            time.sleep(0.03)
        self.button("left", False)

    def wheel(self, dx, dy):
        """Scroll by `dy` notches vertically and `dx` horizontally; positive is away from the user and right."""
        raise NotImplementedError

    def key(self, name, down):
        """Press or release a key by the names of `plan.SAFE_KEYS`, a modifier or `escape`."""
        raise NotImplementedError

    def text(self, text):
        """Type `text` as characters, whatever the keyboard layout: the way an input method commits it."""
        raise NotImplementedError

    def compose(self, window, composing, result):
        """Run an input-method composition of `composing` that commits `result`, where the OS allows it."""
        self.text(result)

    def maximize(self, window):
        raise NotImplementedError

    def minimize(self, window):
        raise NotImplementedError

    def restore(self, window):
        raise NotImplementedError

    def resize(self, window, width, height):
        """Set the outer size of `window` in pixels."""
        raise NotImplementedError

    def shift(self, window, dx, dy):
        """Move `window` by that many pixels, without the pointer."""
        raise NotImplementedError

    def request_close(self, window):
        """Ask the window to close the way the keyboard does."""
        raise NotImplementedError

    def force_close(self, window):
        """Ask again by a message when the first request did nothing."""
        raise NotImplementedError

    def dismiss(self, window):
        """Close a window the program opened besides its own (a dialog)."""
        raise NotImplementedError

    def screen_size(self):
        raise NotImplementedError

    def describe(self, window):
        """A line about a window that stopped answering, for the failure message."""
        return ""

    def crash_report(self, pid, folder):
        """What the system kept about process `pid`, which a signal ended: a summary for the failure message,
        with the whole of it written into `folder`."""
        return ""

    def kill_tree(self, pid):
        """End process `pid` and the programs it started."""
        try:
            os.kill(pid, signal.SIGKILL)
        except OSError:
            pass

    def close(self):
        """Release what the driver holds."""
