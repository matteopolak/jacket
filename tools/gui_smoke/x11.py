"""The X11 driver: the XTest extension fakes a pointer and keyboard on the display `$DISPLAY`, which
CI provides with `xvfb-run`. The events go through the server's input path, so a program sees what
a real device would cause. Standard library only (ctypes over libX11 and libXtst).

A bare Xvfb has no window manager, so maximise, minimise and close are sent the way a manager
would send them (a resize of the window, WM_DELETE_WINDOW). A window that stops answering is not
detected: X has no standard ping the programs here answer.
"""

import ctypes
import ctypes.util
import shutil
import subprocess
import time

from desktop import Desktop

x11 = ctypes.CDLL(ctypes.util.find_library("X11"))
xtst = ctypes.CDLL(ctypes.util.find_library("Xtst"))

Window = ctypes.c_ulong
x11.XOpenDisplay.restype = ctypes.c_void_p
x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
x11.XDefaultRootWindow.restype = Window
x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
x11.XInternAtom.restype = ctypes.c_ulong
x11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
x11.XQueryTree.argtypes = [ctypes.c_void_p, Window, ctypes.POINTER(Window), ctypes.POINTER(Window),
                           ctypes.POINTER(ctypes.POINTER(Window)), ctypes.POINTER(ctypes.c_uint)]
x11.XFree.argtypes = [ctypes.c_void_p]
x11.XGetWindowProperty.argtypes = [ctypes.c_void_p, Window, ctypes.c_ulong, ctypes.c_long, ctypes.c_long, ctypes.c_int,
                                   ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong), ctypes.POINTER(ctypes.c_int),
                                   ctypes.POINTER(ctypes.c_ulong), ctypes.POINTER(ctypes.c_ulong),
                                   ctypes.POINTER(ctypes.POINTER(ctypes.c_ubyte))]
x11.XTranslateCoordinates.argtypes = [ctypes.c_void_p, Window, Window, ctypes.c_int, ctypes.c_int,
                                      ctypes.POINTER(ctypes.c_int), ctypes.POINTER(ctypes.c_int), ctypes.POINTER(Window)]
x11.XKeysymToKeycode.restype = ctypes.c_ubyte
x11.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
x11.XStringToKeysym.restype = ctypes.c_ulong
x11.XStringToKeysym.argtypes = [ctypes.c_char_p]
x11.XChangeKeyboardMapping.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.POINTER(ctypes.c_ulong), ctypes.c_int]
x11.XDisplayKeycodes.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_int), ctypes.POINTER(ctypes.c_int)]
x11.XMoveWindow.argtypes = [ctypes.c_void_p, Window, ctypes.c_int, ctypes.c_int]
x11.XResizeWindow.argtypes = [ctypes.c_void_p, Window, ctypes.c_uint, ctypes.c_uint]
x11.XMoveResizeWindow.argtypes = [ctypes.c_void_p, Window, ctypes.c_int, ctypes.c_int, ctypes.c_uint, ctypes.c_uint]
x11.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
x11.XFlush.argtypes = [ctypes.c_void_p]
x11.XSetInputFocus.argtypes = [ctypes.c_void_p, Window, ctypes.c_int, ctypes.c_ulong]
x11.XRaiseWindow.argtypes = [ctypes.c_void_p, Window]
x11.XSendEvent.argtypes = [ctypes.c_void_p, Window, ctypes.c_int, ctypes.c_long, ctypes.c_void_p]
x11.XDestroyWindow.argtypes = [ctypes.c_void_p, Window]
xtst.XTestFakeMotionEvent.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_ulong]
xtst.XTestFakeButtonEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
xtst.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]

IS_VIEWABLE = 2
BUTTONS = {"left": 1, "middle": 2, "right": 3}
SPECIAL_KEYS = {
    "enter": "Return", "tab": "Tab", "space": "space", "backspace": "BackSpace", "delete": "Delete", "escape": "Escape",
    "left": "Left", "up": "Up", "right": "Right", "down": "Down", "home": "Home", "end": "End",
    "pageup": "Prior", "pagedown": "Next", "ctrl": "Control_L", "shift": "Shift_L", "alt": "Alt_L", "f4": "F4",
    "-": "minus", "=": "equal", "[": "bracketleft", "]": "bracketright", ",": "comma", ".": "period", "/": "slash",
}
CLIENT_MESSAGE = 33
SUBSTRUCTURE_MASK = 0x180000


class XClientMessage(ctypes.Structure):
    _fields_ = [("type", ctypes.c_int), ("serial", ctypes.c_ulong), ("send_event", ctypes.c_int), ("display", ctypes.c_void_p),
                ("window", Window), ("message_type", ctypes.c_ulong), ("format", ctypes.c_int), ("data", ctypes.c_long * 5)]


class XWindowAttributes(ctypes.Structure):
    _fields_ = [("x", ctypes.c_int), ("y", ctypes.c_int), ("width", ctypes.c_int), ("height", ctypes.c_int),
                ("border_width", ctypes.c_int), ("depth", ctypes.c_int), ("visual", ctypes.c_void_p), ("root", Window),
                ("class", ctypes.c_int), ("bit_gravity", ctypes.c_int), ("win_gravity", ctypes.c_int),
                ("backing_store", ctypes.c_int), ("backing_planes", ctypes.c_ulong), ("backing_pixel", ctypes.c_ulong),
                ("save_under", ctypes.c_int), ("colormap", ctypes.c_ulong), ("map_installed", ctypes.c_int),
                ("map_state", ctypes.c_int), ("all_event_masks", ctypes.c_long), ("your_event_mask", ctypes.c_long),
                ("do_not_propagate_mask", ctypes.c_long), ("override_redirect", ctypes.c_int), ("screen", ctypes.c_void_p)]


x11.XGetWindowAttributes.argtypes = [ctypes.c_void_p, Window, ctypes.POINTER(XWindowAttributes)]


@ctypes.CFUNCTYPE(ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p)
def ignore_x_error(display, event):
    """A window can vanish between two calls (the program closed it): that is an answer, not a crash of the harness."""
    return 0


x11.XSetErrorHandler.argtypes = [ctypes.c_void_p]
x11.XSetErrorHandler.restype = ctypes.c_void_p


def thread_report(pid):
    """Each thread's calls in process `pid`, or why `gdb` cannot show them and what to do about it."""
    if not shutil.which("gdb"):
        return "(no thread report: gdb is not installed; `sudo apt-get install gdb`)"
    try:
        gdb = subprocess.run(["gdb", "-nx", "--batch", "-p", str(pid), "-ex", "thread apply all backtrace 20"],
                             capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=60)
    except subprocess.TimeoutExpired:
        return "(no thread report: gdb did not finish)"
    start = gdb.stdout.find("\nThread ")
    if start < 0:
        # gdb explains a refused attach on stdout; stderr then names an errno of a later call.
        reason = "\n".join(part for part in (gdb.stdout.strip(), gdb.stderr.strip()) if part)
        if "ptrace_scope" in reason or "Operation not permitted" in reason:
            reason += "\nto let gdb attach: `sudo sysctl kernel.yama.ptrace_scope=0`"
        return "(no thread report)\n" + reason
    return "\n".join(gdb.stdout[start:].strip().splitlines()[:120])


class X11Desktop(Desktop):
    name = "linux"

    def __init__(self):
        x11.XSetErrorHandler(ignore_x_error)
        self.display = x11.XOpenDisplay(None)
        if not self.display:
            raise SystemExit("gui_smoke: cannot open the X display; run it under xvfb-run")
        self.root = x11.XDefaultRootWindow(self.display)
        self.pid_atom = x11.XInternAtom(self.display, b"_NET_WM_PID", 0)
        self.protocols = x11.XInternAtom(self.display, b"WM_PROTOCOLS", 0)
        self.delete = x11.XInternAtom(self.display, b"WM_DELETE_WINDOW", 0)
        self.original = {}
        self.baseline = set(self.children(self.root))

    def attributes(self, window):
        attributes = XWindowAttributes()
        if not x11.XGetWindowAttributes(self.display, window, ctypes.byref(attributes)):
            return None
        return attributes

    def pid_of(self, window):
        kind, fmt = ctypes.c_ulong(), ctypes.c_int()
        count, after = ctypes.c_ulong(), ctypes.c_ulong()
        data = ctypes.POINTER(ctypes.c_ubyte)()
        x11.XGetWindowProperty(self.display, window, self.pid_atom, 0, 1, 0, 0, ctypes.byref(kind), ctypes.byref(fmt),
                               ctypes.byref(count), ctypes.byref(after), ctypes.byref(data))
        if not data or count.value == 0:
            return None
        value = ctypes.cast(data, ctypes.POINTER(ctypes.c_ulong))[0]
        x11.XFree(data)
        return value

    def children(self, window):
        root, parent = Window(), Window()
        kids = ctypes.POINTER(Window)()
        count = ctypes.c_uint()
        x11.XQueryTree(self.display, window, ctypes.byref(root), ctypes.byref(parent), ctypes.byref(kids), ctypes.byref(count))
        found = [kids[i] for i in range(count.value)]
        if kids:
            x11.XFree(kids)
        return found

    def windows_of(self, pid):
        found = []
        pending = self.children(self.root)
        while pending:
            window = pending.pop(0)
            attributes = self.attributes(window)
            if attributes is None or attributes.map_state != IS_VIEWABLE:
                continue
            owner = self.pid_of(window)
            # A program that does not set _NET_WM_PID is found as the new window that has none.
            mine = owner == pid or (owner is None and window not in self.baseline)
            if mine and attributes.width > 2 and attributes.height > 2:
                found.append(window)
            else:
                pending.extend(self.children(window)[:50])  # a window manager's frame holds the program's window
        return found

    def client_rect(self, window):
        attributes = self.attributes(window)
        x, y, child = ctypes.c_int(), ctypes.c_int(), Window()
        x11.XTranslateCoordinates(self.display, window, self.root, 0, 0, ctypes.byref(x), ctypes.byref(y), ctypes.byref(child))
        return x.value, y.value, attributes.width, attributes.height

    def responsive(self, window, timeout):
        return self.attributes(window) is not None

    def describe(self, window):
        """What each thread of the window's program is doing (from `gdb`)."""
        pid = self.pid_of(window)
        if pid is None:
            return "(no thread report: the window does not say which process owns it)"
        return thread_report(pid)

    def focus(self, window):
        x11.XRaiseWindow(self.display, window)
        x11.XSetInputFocus(self.display, window, 1, 0)
        x11.XSync(self.display, 0)

    def lose_focus(self, window):
        x11.XSetInputFocus(self.display, self.root, 1, 0)
        x11.XSync(self.display, 0)
        time.sleep(0.3)
        self.focus(window)

    def screen_size(self):
        attributes = self.attributes(self.root)
        return attributes.width, attributes.height

    def move(self, x, y):
        xtst.XTestFakeMotionEvent(self.display, -1, int(x), int(y), 0)
        x11.XSync(self.display, 0)

    def button(self, name, down):
        xtst.XTestFakeButtonEvent(self.display, BUTTONS[name], 1 if down else 0, 0)
        x11.XSync(self.display, 0)

    def wheel(self, dx, dy):
        for amount, up, down in ((dy, 4, 5), (dx, 7, 6)):
            for _ in range(abs(amount)):
                code = up if amount > 0 else down
                xtst.XTestFakeButtonEvent(self.display, code, 1, 0)
                xtst.XTestFakeButtonEvent(self.display, code, 0, 0)
        x11.XSync(self.display, 0)

    def keycode(self, name):
        symbol = x11.XStringToKeysym(SPECIAL_KEYS.get(name, name).encode())
        return x11.XKeysymToKeycode(self.display, symbol)

    def key(self, name, down):
        xtst.XTestFakeKeyEvent(self.display, self.keycode(name), 1 if down else 0, 0)
        x11.XSync(self.display, 0)

    def text(self, text):
        """Type each character by giving a spare keycode its keysym for the moment, as `xdotool type` does."""
        low, high = ctypes.c_int(), ctypes.c_int()
        x11.XDisplayKeycodes(self.display, ctypes.byref(low), ctypes.byref(high))
        spare = high.value
        for character in text:
            code = ord(character)
            symbol = code if code < 0x100 else 0x01000000 + code
            if character == "\t":
                symbol = x11.XStringToKeysym(b"Tab")
            elif character == "\n":
                symbol = x11.XStringToKeysym(b"Return")
            mapping = (ctypes.c_ulong * 1)(symbol)
            x11.XChangeKeyboardMapping(self.display, spare, 1, mapping, 1)
            x11.XSync(self.display, 0)
            xtst.XTestFakeKeyEvent(self.display, spare, 1, 0)
            xtst.XTestFakeKeyEvent(self.display, spare, 0, 0)
            x11.XSync(self.display, 0)
        x11.XChangeKeyboardMapping(self.display, spare, 1, (ctypes.c_ulong * 1)(0), 1)
        x11.XSync(self.display, 0)

    def maximize(self, window):
        x, y, width, height = self.client_rect(window)
        self.original[window] = (x, y, width, height)
        screen_width, screen_height = self.screen_size()
        x11.XMoveResizeWindow(self.display, window, 0, 0, screen_width, screen_height)
        x11.XSync(self.display, 0)

    def minimize(self, window):
        """Nothing minimises without a window manager; a pause lets a frame run with the pointer elsewhere."""
        time.sleep(0.1)

    def restore(self, window):
        if window in self.original:
            x, y, width, height = self.original.pop(window)
            x11.XMoveResizeWindow(self.display, window, x, y, width, height)
            x11.XSync(self.display, 0)

    def resize(self, window, width, height):
        x11.XResizeWindow(self.display, window, max(width, 1), max(height, 1))
        x11.XSync(self.display, 0)

    def shift(self, window, dx, dy):
        x, y, _, _ = self.client_rect(window)
        x11.XMoveWindow(self.display, window, x + dx, y + dy)
        x11.XSync(self.display, 0)

    def send_delete(self, window):
        message = XClientMessage(type=CLIENT_MESSAGE, window=window, message_type=self.protocols, format=32)
        message.data[0] = self.delete
        x11.XSendEvent(self.display, window, 0, 0, ctypes.byref(message))
        x11.XSync(self.display, 0)

    def request_close(self, window):
        self.send_delete(window)

    def force_close(self, window):
        x11.XDestroyWindow(self.display, window)
        x11.XSync(self.display, 0)

    def dismiss(self, window):
        self.send_delete(window)
