"""The Windows driver: `SendInput` into the interactive desktop, so every message a user's input
causes (WM_NCHITTEST, WM_SETCURSOR, WM_MOUSEMOVE, WM_CHAR, the sizing loop...) runs in the program.

Needs a logged-in desktop session of the same user. It sets per-monitor DPI awareness so the pixels it
computes are the pixels `SendInput` moves over. Standard library only (ctypes).
"""

import ctypes
import subprocess
import time
from ctypes import wintypes

from desktop import Desktop
from plan import FRAME_SPOTS

user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
dwmapi = ctypes.WinDLL("dwmapi", use_last_error=True)

ULONG_PTR = ctypes.c_size_t
LRESULT = ctypes.c_ssize_t
WNDENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

INPUT_MOUSE, INPUT_KEYBOARD = 0, 1
MOUSEEVENTF_MOVE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_VIRTUALDESK = 0x1, 0x8000, 0x4000
MOUSEEVENTF_WHEEL, MOUSEEVENTF_HWHEEL = 0x800, 0x1000
MOUSE_BUTTONS = {
    "left": (0x2, 0x4),
    "right": (0x8, 0x10),
    "middle": (0x20, 0x40),
}
KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE = 0x1, 0x2, 0x4

SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN = 76, 77, 78, 79
SW_MINIMIZE, SW_MAXIMIZE, SW_RESTORE, SW_SHOWNOACTIVATE = 6, 3, 9, 4
SWP_NOZORDER, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE = 0x4, 0x10, 0x2, 0x1
GWL_STYLE, GWL_EXSTYLE = -16, -20
WS_CHILD, WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE = 0x40000000, 0x80, 0x08000000
WM_NULL, WM_CLOSE, WM_NCHITTEST = 0x0, 0x10, 0x84
WM_CHAR, WM_IME_STARTCOMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_COMPOSITION, WM_IME_CHAR = 0x102, 0x10D, 0x10E, 0x10F, 0x286
GCS_COMPSTR, GCS_CURSORPOS, GCS_RESULTSTR = 0x8, 0x80, 0x800
SMTO_ABORTIFHUNG, SMTO_BLOCK = 0x2, 0x1
HTCAPTION, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT = 2, 10, 11, 12, 13, 14, 15, 16, 17
DWMWA_EXTENDED_FRAME_BOUNDS = 9
SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SEM_NOOPENFILEERRORBOX = 0x1, 0x2, 0x8000

# The hit-test codes each frame spot should find.
SPOT_HITS = {
    "title": {HTCAPTION},
    "title_left": {HTCAPTION},
    "left_edge": {HTLEFT},
    "right_edge": {HTRIGHT},
    "bottom_edge": {HTBOTTOM},
    "top_edge": {HTTOP},
    "bottom_right": {HTBOTTOMRIGHT},
    "top_left": {HTTOPLEFT},
}

VK = {
    "enter": 0x0D, "tab": 0x09, "space": 0x20, "backspace": 0x08, "delete": 0x2E, "escape": 0x1B,
    "left": 0x25, "up": 0x26, "right": 0x27, "down": 0x28, "home": 0x24, "end": 0x23,
    "pageup": 0x21, "pagedown": 0x22, "ctrl": 0x11, "shift": 0x10, "alt": 0x12,
    "f4": 0x73, "-": 0xBD, "=": 0xBB, "[": 0xDB, "]": 0xDD, ",": 0xBC, ".": 0xBE, "/": 0xBF,
}
EXTENDED = {"delete", "left", "up", "right", "down", "home", "end", "pageup", "pagedown"}


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [("dx", wintypes.LONG), ("dy", wintypes.LONG), ("mouseData", wintypes.DWORD),
                ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ULONG_PTR)]


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", wintypes.WORD), ("wScan", wintypes.WORD), ("dwFlags", wintypes.DWORD),
                ("time", wintypes.DWORD), ("dwExtraInfo", ULONG_PTR)]


class HARDWAREINPUT(ctypes.Structure):
    _fields_ = [("uMsg", wintypes.DWORD), ("wParamL", wintypes.WORD), ("wParamH", wintypes.WORD)]


class INPUT_UNION(ctypes.Union):
    _fields_ = [("mi", MOUSEINPUT), ("ki", KEYBDINPUT), ("hi", HARDWAREINPUT)]


class INPUT(ctypes.Structure):
    _anonymous_ = ("u",)
    _fields_ = [("type", wintypes.DWORD), ("u", INPUT_UNION)]


user32.SendInput.argtypes = [wintypes.UINT, ctypes.POINTER(INPUT), ctypes.c_int]
user32.SendInput.restype = wintypes.UINT
user32.EnumWindows.argtypes = [WNDENUMPROC, wintypes.LPARAM]
user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user32.GetCursorPos.argtypes = [ctypes.POINTER(wintypes.POINT)]
user32.WindowFromPoint.argtypes = [wintypes.POINT]
user32.WindowFromPoint.restype = wintypes.HWND
user32.IsWindowVisible.argtypes = [wintypes.HWND]
user32.IsWindow.argtypes = [wintypes.HWND]
user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.GetClientRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
user32.GetWindowLongW.argtypes = [wintypes.HWND, ctypes.c_int]
user32.GetWindowLongW.restype = wintypes.LONG
user32.SendMessageTimeoutW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM,
                                       wintypes.UINT, wintypes.UINT, ctypes.POINTER(ULONG_PTR)]
user32.SendMessageTimeoutW.restype = LRESULT
user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user32.ShowWindow.argtypes = [wintypes.HWND, ctypes.c_int]
user32.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.UINT]
user32.SetForegroundWindow.argtypes = [wintypes.HWND]
user32.GetForegroundWindow.restype = wintypes.HWND
user32.IsIconic.argtypes = [wintypes.HWND]
user32.IsZoomed.argtypes = [wintypes.HWND]
user32.IsHungAppWindow.argtypes = [wintypes.HWND]
user32.MapVirtualKeyW.argtypes = [wintypes.UINT, wintypes.UINT]
user32.GetSystemMetrics.argtypes = [ctypes.c_int]
user32.CreateWindowExW.argtypes = [wintypes.DWORD, wintypes.LPCWSTR, wintypes.LPCWSTR, wintypes.DWORD, ctypes.c_int, ctypes.c_int,
                                   ctypes.c_int, ctypes.c_int, wintypes.HWND, wintypes.HMENU, wintypes.HINSTANCE, wintypes.LPVOID]
user32.CreateWindowExW.restype = wintypes.HWND
user32.DestroyWindow.argtypes = [wintypes.HWND]
user32.PeekMessageW.argtypes = [ctypes.POINTER(wintypes.MSG), wintypes.HWND, wintypes.UINT, wintypes.UINT, wintypes.UINT]
user32.DispatchMessageW.argtypes = [ctypes.POINTER(wintypes.MSG)]
dwmapi.DwmGetWindowAttribute.argtypes = [wintypes.HWND, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD]


TH32CS_SNAPPROCESS = 0x2
PROCESS_QUERY_LIMITED_INFORMATION = 0x1000


class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [("dwSize", wintypes.DWORD), ("cntUsage", wintypes.DWORD), ("th32ProcessID", wintypes.DWORD),
                ("th32DefaultHeapID", ULONG_PTR), ("th32ModuleID", wintypes.DWORD), ("cntThreads", wintypes.DWORD),
                ("th32ParentProcessID", wintypes.DWORD), ("pcPriClassBase", wintypes.LONG), ("dwFlags", wintypes.DWORD),
                ("szExeFile", wintypes.WCHAR * 260)]


kernel32.CreateToolhelp32Snapshot.argtypes = [wintypes.DWORD, wintypes.DWORD]
kernel32.CreateToolhelp32Snapshot.restype = wintypes.HANDLE
kernel32.Process32FirstW.argtypes = [wintypes.HANDLE, ctypes.POINTER(PROCESSENTRY32W)]
kernel32.Process32NextW.argtypes = [wintypes.HANDLE, ctypes.POINTER(PROCESSENTRY32W)]
kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
kernel32.OpenProcess.restype = wintypes.HANDLE
kernel32.GetProcessTimes.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 4
kernel32.CloseHandle.argtypes = [wintypes.HANDLE]


def process_family(pid):
    """`pid` and every process started under it: a program may hand its window to a child it starts."""
    snapshot = kernel32.CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
    parents = {}
    entry = PROCESSENTRY32W(dwSize=ctypes.sizeof(PROCESSENTRY32W))
    more = kernel32.Process32FirstW(snapshot, ctypes.byref(entry))
    while more:
        parents[entry.th32ProcessID] = entry.th32ParentProcessID
        more = kernel32.Process32NextW(snapshot, ctypes.byref(entry))
    kernel32.CloseHandle(snapshot)
    family = {pid}
    grew = True
    while grew:
        grew = False
        for child, parent in parents.items():
            if parent in family and child not in family:
                family.add(child)
                grew = True
    return family


def cpu_seconds(pid):
    """The processor time `pid` has used, or None when it cannot be asked."""
    handle = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    if not handle:
        return None
    times = [wintypes.FILETIME() for _ in range(4)]
    ok = kernel32.GetProcessTimes(handle, *[ctypes.byref(t) for t in times])
    kernel32.CloseHandle(handle)
    if not ok:
        return None
    return sum((t.dwHighDateTime << 32 | t.dwLowDateTime) for t in times[2:]) / 1e7


TH32CS_SNAPTHREAD = 0x4
THREAD_ACCESS = 0x2 | 0x8 | 0x40  # suspend and resume, read the context, query
PROCESS_VM_READ, PROCESS_QUERY_INFORMATION = 0x10, 0x400
CONTEXT_CONTROL_INTEGER = 0x100000 | 0x1 | 0x2
CONTEXT_SIZE, CONTEXT_FLAGS, CONTEXT_RSP, CONTEXT_RIP = 1232, 0x30, 0x98, 0xF8
LIST_MODULES_ALL = 0x3
psapi = ctypes.WinDLL("psapi", use_last_error=True)


class THREADENTRY32(ctypes.Structure):
    _fields_ = [("dwSize", wintypes.DWORD), ("cntUsage", wintypes.DWORD), ("th32ThreadID", wintypes.DWORD),
                ("th32OwnerProcessID", wintypes.DWORD), ("tpBasePri", wintypes.LONG), ("tpDeltaPri", wintypes.LONG),
                ("dwFlags", wintypes.DWORD)]


class MODULEINFO(ctypes.Structure):
    _fields_ = [("lpBaseOfDll", ctypes.c_void_p), ("SizeOfImage", wintypes.DWORD), ("EntryPoint", ctypes.c_void_p)]


kernel32.Thread32First.argtypes = [wintypes.HANDLE, ctypes.POINTER(THREADENTRY32)]
kernel32.Thread32Next.argtypes = [wintypes.HANDLE, ctypes.POINTER(THREADENTRY32)]
kernel32.OpenThread.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
kernel32.OpenThread.restype = wintypes.HANDLE
kernel32.SuspendThread.argtypes = [wintypes.HANDLE]
kernel32.ResumeThread.argtypes = [wintypes.HANDLE]
kernel32.GetThreadContext.argtypes = [wintypes.HANDLE, ctypes.c_void_p]
kernel32.ReadProcessMemory.argtypes = [wintypes.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]
psapi.EnumProcessModulesEx.argtypes = [wintypes.HANDLE, ctypes.POINTER(ctypes.c_void_p), wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.DWORD]
psapi.GetModuleInformation.argtypes = [wintypes.HANDLE, ctypes.c_void_p, ctypes.POINTER(MODULEINFO), wintypes.DWORD]
psapi.GetModuleFileNameExW.argtypes = [wintypes.HANDLE, ctypes.c_void_p, wintypes.LPWSTR, wintypes.DWORD]


def process_modules(handle):
    """`(name, base, size)` of each module loaded in the process; the first is its program."""
    modules = (ctypes.c_void_p * 1024)()
    needed = wintypes.DWORD()
    psapi.EnumProcessModulesEx(handle, modules, ctypes.sizeof(modules), ctypes.byref(needed), LIST_MODULES_ALL)
    found = []
    for index in range(min(needed.value // ctypes.sizeof(ctypes.c_void_p), 1024)):
        info = MODULEINFO()
        psapi.GetModuleInformation(handle, modules[index], ctypes.byref(info), ctypes.sizeof(info))
        path = ctypes.create_unicode_buffer(520)
        psapi.GetModuleFileNameExW(handle, modules[index], path, 520)
        found.append((path.value.replace("\\", "/").rsplit("/", 1)[-1], info.lpBaseOfDll or 0, info.SizeOfImage))
    return found


def where(address, modules):
    """`module+0xoffset` for an address; the program itself is written `APP`, which the runner can look up."""
    for index, (name, base, size) in enumerate(modules):
        if base <= address < base + size:
            return f"{'APP' if index == 0 else name}+0x{address - base:x}"
    return f"0x{address:x}"


def thread_report(pid, frames=14):
    """Where each thread of a stuck process is: its instruction pointer, and the return addresses into the program
    found on its stack, newest first. The program's addresses are symbolised later (`APP+0x...`). A stack scan finds
    more than the real frames; the real ones are among them, in order."""
    process = kernel32.OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION, False, pid)
    if not process:
        return ""
    lines = []
    try:
        modules = process_modules(process)
        image = modules[0] if modules else None
        snapshot = kernel32.CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)
        entry = THREADENTRY32(dwSize=ctypes.sizeof(THREADENTRY32))
        more = kernel32.Thread32First(snapshot, ctypes.byref(entry))
        threads = []
        while more:
            if entry.th32OwnerProcessID == pid:
                threads.append(entry.th32ThreadID)
            more = kernel32.Thread32Next(snapshot, ctypes.byref(entry))
        kernel32.CloseHandle(snapshot)
        for tid in threads:
            thread = kernel32.OpenThread(THREAD_ACCESS, False, tid)
            if not thread:
                continue
            raw = ctypes.create_string_buffer(CONTEXT_SIZE + 16)
            aligned = (ctypes.addressof(raw) + 15) & ~15
            ctypes.c_uint32.from_address(aligned + CONTEXT_FLAGS).value = CONTEXT_CONTROL_INTEGER
            kernel32.SuspendThread(thread)
            got = kernel32.GetThreadContext(thread, ctypes.c_void_p(aligned))
            rip = ctypes.c_uint64.from_address(aligned + CONTEXT_RIP).value
            rsp = ctypes.c_uint64.from_address(aligned + CONTEXT_RSP).value
            stack = ctypes.create_string_buffer(16384)
            copied = ctypes.c_size_t()
            if got:
                kernel32.ReadProcessMemory(process, ctypes.c_void_p(rsp), stack, 16384, ctypes.byref(copied))
            kernel32.ResumeThread(thread)
            kernel32.CloseHandle(thread)
            if not got:
                continue
            found = []
            for offset in range(0, copied.value - 7, 8):
                value = int.from_bytes(stack.raw[offset:offset + 8], "little")
                if image and image[1] <= value < image[1] + image[2]:
                    found.append(where(value, modules))
                if len(found) == frames:
                    break
            lines.append(f"thread {tid}: at {where(rip, modules)}; the program's addresses on its stack: {', '.join(found) or 'none'}")
    finally:
        kernel32.CloseHandle(process)
    return "\n".join(lines)


def prepare_process():
    """Called once before launching programs: per-monitor DPI awareness for this process, and no
    crash dialogs (the error mode is inherited, so a crashing program exits instead of waiting for a click)."""
    try:
        user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    except (AttributeError, OSError):
        pass
    kernel32.SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX)


def make_input(kind, **fields):
    item = INPUT(type=kind)
    target = item.mi if kind == INPUT_MOUSE else item.ki
    for name, value in fields.items():
        setattr(target, name, value)
    return item


def send(*items):
    array = (INPUT * len(items))(*items)
    sent = user32.SendInput(len(items), array, ctypes.sizeof(INPUT))
    if sent != len(items):
        raise OSError(f"SendInput sent {sent} of {len(items)} events (error {ctypes.get_last_error()}): "
                      "the process has no interactive desktop")


def rect_of(function, window):
    rect = wintypes.RECT()
    function(window, ctypes.byref(rect))
    return rect.left, rect.top, rect.right, rect.bottom


class Win32Desktop(Desktop):
    name = "windows"

    def __init__(self):
        super().__init__()
        self.helper = None
        self.main = {}
        self.target = None  # the process of the window last brought to the front

    def windows_of(self, pid):
        found = []
        family = process_family(pid)

        @WNDENUMPROC
        def visit(window, _):
            owner = wintypes.DWORD()
            user32.GetWindowThreadProcessId(window, ctypes.byref(owner))
            if owner.value not in family or not user32.IsWindowVisible(window):
                return True
            style = user32.GetWindowLongW(window, GWL_STYLE)
            extended = user32.GetWindowLongW(window, GWL_EXSTYLE)
            if style & WS_CHILD or extended & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE):
                return True
            left, top, right, bottom = rect_of(user32.GetWindowRect, window)
            if right - left < 2 or bottom - top < 2:
                return True
            found.append(window)
            return True

        user32.EnumWindows(visit, 0)
        return found[::-1]

    def client_rect(self, window):
        _, _, right, bottom = rect_of(user32.GetClientRect, window)
        origin = wintypes.POINT(0, 0)
        user32.ClientToScreen(window, ctypes.byref(origin))
        return origin.x, origin.y, max(right, 1), max(bottom, 1)

    def frame_bounds(self, window):
        """The visible frame: `GetWindowRect` includes the invisible resize borders Windows 10 adds."""
        rect = wintypes.RECT()
        if dwmapi.DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, ctypes.byref(rect), ctypes.sizeof(rect)) == 0:
            return rect.left, rect.top, rect.right, rect.bottom
        return rect_of(user32.GetWindowRect, window)

    def hit_test(self, window, x, y):
        result = ULONG_PTR()
        lparam = ((y & 0xFFFF) << 16) | (x & 0xFFFF)
        ok = user32.SendMessageTimeoutW(window, WM_NCHITTEST, 0, lparam, SMTO_ABORTIFHUNG, 2000, ctypes.byref(result))
        return ctypes.c_int32(result.value).value if ok else None

    def frame_point(self, window, spot):
        """A point where the program itself answers the spot's hit-test code: the system frame answers
        for a system title bar, the program for an integrated one. Falls back to the frame's geometry."""
        left, top, right, bottom = self.frame_bounds(window)
        cx, cy, cw, ch = self.client_rect(window)
        wanted = SPOT_HITS[spot]
        mid_x, mid_y = (left + right) // 2, (top + bottom) // 2
        if spot == "title_left":
            mid_x = left + (right - left) // 10
        candidates = {
            "title": [(mid_x, y) for y in range(top + 2, cy + 40, 3)],
            "title_left": [(mid_x, y) for y in range(top + 2, cy + 40, 3)],
            "left_edge": [(x, mid_y) for x in range(left - 6, left + 10)],
            "right_edge": [(x, mid_y) for x in range(right + 6, right - 10, -1)],
            "bottom_edge": [(mid_x, y) for y in range(bottom + 6, bottom - 10, -1)],
            "top_edge": [(mid_x, y) for y in range(top - 6, top + 10)],
            "bottom_right": [(right + 4 - i, bottom + 4 - i) for i in range(14)],
            "top_left": [(left - 4 + i, top - 4 + i) for i in range(14)],
        }[spot]
        for x, y in candidates:
            if self.hit_test(window, x, y) in wanted:
                return x, y
        fx, fy = FRAME_SPOTS[spot]
        return round(cx + fx * cw), round(cy + fy * ch)

    def where(self, window):
        return f"under={'ours' if self.pointer_owner() == self.target else 'other'} client={self.client_rect(window)}"

    def responsive(self, window, timeout):
        result = ULONG_PTR()
        # No SMTO_ABORTIFHUNG: a program drawing on a software GPU can go seconds between two messages and is
        # slow, not hung; only an answer that never comes within `timeout` is a hang.
        ok = user32.SendMessageTimeoutW(window, WM_NULL, 0, 0, SMTO_BLOCK, int(timeout * 1000), ctypes.byref(result))
        return bool(ok) and user32.IsWindow(window) != 0

    def describe(self, window):
        """The state of a window that stopped answering: its show state and whether its program is busy."""
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(window, ctypes.byref(owner))
        tests = (("visible", user32.IsWindowVisible), ("minimized", user32.IsIconic), ("maximized", user32.IsZoomed),
                 ("marked hung by Windows", user32.IsHungAppWindow), ("still a window", user32.IsWindow))
        flags = [name for name, test in tests if test(window)]
        before = cpu_seconds(owner.value)
        time.sleep(1)
        after = cpu_seconds(owner.value)
        used = "unknown" if before is None or after is None else f"{after - before:.2f} s"
        report = f"window is {', '.join(flags) or 'gone'}; the program used {used} of processor time in the next second"
        try:
            return report + "\n" + thread_report(owner.value)
        except OSError as error:
            return report + f"\n(no thread report: {error})"

    def kill_tree(self, pid):
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(pid)], capture_output=True)

    def focus(self, window):
        if user32.IsIconic(window):
            user32.ShowWindow(window, SW_RESTORE)
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(window, ctypes.byref(owner))
        self.target = owner.value
        if user32.GetForegroundWindow() == window:
            return
        # Windows lets a process take the foreground only after it received input: tap Alt first.
        send(make_input(INPUT_KEYBOARD, wVk=VK["alt"], dwFlags=0), make_input(INPUT_KEYBOARD, wVk=VK["alt"], dwFlags=KEYEVENTF_KEYUP))
        user32.SetForegroundWindow(window)
        time.sleep(0.05)

    def lose_focus(self, window):
        if not self.helper or not user32.IsWindow(self.helper):
            self.helper = user32.CreateWindowExW(WS_EX_TOOLWINDOW, "STATIC", "gui_smoke focus", 0x90000000, 0, 0, 120, 60, None, None, None, None)
        user32.ShowWindow(self.helper, SW_SHOWNOACTIVATE)
        send(make_input(INPUT_KEYBOARD, wVk=VK["alt"], dwFlags=0), make_input(INPUT_KEYBOARD, wVk=VK["alt"], dwFlags=KEYEVENTF_KEYUP))
        user32.SetForegroundWindow(self.helper)
        self.pump()
        time.sleep(0.3)
        user32.DestroyWindow(self.helper)
        self.helper = None
        self.focus(window)

    def pump(self):
        message = wintypes.MSG()
        while user32.PeekMessageW(ctypes.byref(message), None, 0, 0, 1):
            user32.DispatchMessageW(ctypes.byref(message))

    def screen_size(self):
        return user32.GetSystemMetrics(SM_CXVIRTUALSCREEN), user32.GetSystemMetrics(SM_CYVIRTUALSCREEN)

    def move(self, x, y):
        vx, vy = user32.GetSystemMetrics(SM_XVIRTUALSCREEN), user32.GetSystemMetrics(SM_YVIRTUALSCREEN)
        width, height = self.screen_size()
        x = min(max(x, vx), vx + width - 1)
        y = min(max(y, vy), vy + height - 1)
        nx = round((x - vx) * 65535 / max(width - 1, 1))
        ny = round((y - vy) * 65535 / max(height - 1, 1))
        send(make_input(INPUT_MOUSE, dx=nx, dy=ny, dwFlags=MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK))

    def pointer_owner(self):
        """The process of the window the pointer is over."""
        point, owner = wintypes.POINT(), wintypes.DWORD()
        user32.GetCursorPos(ctypes.byref(point))
        user32.GetWindowThreadProcessId(user32.WindowFromPoint(point), ctypes.byref(owner))
        return owner.value

    def button(self, name, down):
        # A press over something else (the taskbar, under a window larger than the screen) would take the keyboard
        # from the program for the rest of the run.
        if not self.let_through(name, down, down and self.pointer_owner() == self.target):
            return False
        press, release = MOUSE_BUTTONS[name]
        send(make_input(INPUT_MOUSE, dwFlags=press if down else release))
        return True

    def wheel(self, dx, dy):
        if dy:
            send(make_input(INPUT_MOUSE, mouseData=ctypes.c_uint32(dy * 120).value, dwFlags=MOUSEEVENTF_WHEEL))
        if dx:
            send(make_input(INPUT_MOUSE, mouseData=ctypes.c_uint32(dx * 120).value, dwFlags=MOUSEEVENTF_HWHEEL))

    def key(self, name, down):
        if name in VK:
            vk = VK[name]
        else:
            vk = ord(name.upper()) if name.isalnum() else None
        if vk is None:
            raise ValueError(f"unknown key {name!r}")
        flags = (KEYEVENTF_EXTENDEDKEY if name in EXTENDED else 0) | (0 if down else KEYEVENTF_KEYUP)
        send(make_input(INPUT_KEYBOARD, wVk=vk, wScan=user32.MapVirtualKeyW(vk, 0), dwFlags=flags))

    def text(self, text):
        units = text.encode("utf-16-le")
        codes = [int.from_bytes(units[i:i + 2], "little") for i in range(0, len(units), 2)]
        for code in codes:
            send(make_input(INPUT_KEYBOARD, wScan=code, dwFlags=KEYEVENTF_UNICODE),
                 make_input(INPUT_KEYBOARD, wScan=code, dwFlags=KEYEVENTF_UNICODE | KEYEVENTF_KEYUP))

    def post(self, window, message, wparam, lparam):
        user32.PostMessageW(window, message, wparam, lparam)

    def compose(self, window, composing, result):
        """The messages an input method sends a window. A test session has no input method to drive,
        so they are posted: the program's handlers run, without a composition context behind them."""
        self.post(window, WM_IME_STARTCOMPOSITION, 0, 0)
        for shown in (composing[:1], composing):
            self.post(window, WM_IME_COMPOSITION, ord(shown[-1]), GCS_COMPSTR | GCS_CURSORPOS)
            time.sleep(0.02)
        self.post(window, WM_IME_COMPOSITION, ord(result[0]), GCS_RESULTSTR)
        for character in result:
            if ord(character) < 0x10000:
                self.post(window, WM_IME_CHAR, ord(character), 1)
        self.post(window, WM_IME_ENDCOMPOSITION, 0, 0)
        self.text(result)

    def maximize(self, window):
        user32.ShowWindow(window, SW_MAXIMIZE)

    def minimize(self, window):
        user32.ShowWindow(window, SW_MINIMIZE)

    def restore(self, window):
        user32.ShowWindow(window, SW_RESTORE)

    def resize(self, window, width, height):
        user32.SetWindowPos(window, None, 0, 0, width, height, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE)

    def shift(self, window, dx, dy):
        left, top, _, _ = rect_of(user32.GetWindowRect, window)
        user32.SetWindowPos(window, None, left + dx, top + dy, 0, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE)

    def request_close(self, window):
        self.focus(window)
        self.key("alt", True)
        self.key("f4", True)
        self.key("f4", False)
        self.key("alt", False)

    def force_close(self, window):
        user32.PostMessageW(window, WM_CLOSE, 0, 0)

    def dismiss(self, window):
        self.focus(window)
        self.key("escape", True)
        self.key("escape", False)
        time.sleep(0.2)
        if user32.IsWindow(window):
            user32.PostMessageW(window, WM_CLOSE, 0, 0)

    def close(self):
        if self.helper:
            user32.DestroyWindow(self.helper)
            self.helper = None
