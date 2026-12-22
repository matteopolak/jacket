"""Run inside the device container: finds the game's window and acts on it as gamescope or a person
would, through the X11 driver of tools/gui_smoke.

    python3 window.py find            prints `ID WIDTH HEIGHT`, or nothing without a window
    python3 window.py resize ID W H
    python3 window.py focus ID        `root` for the id takes focus away from every window
    python3 window.py close ID        WM_DELETE_WINDOW
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "gui_smoke"))

from x11 import IS_VIEWABLE, X11Desktop  # noqa: E402


def main(command, arguments):
    desktop = X11Desktop()
    if command == "find":
        for window in desktop.children(desktop.root):
            attributes = desktop.attributes(window)
            # gamescope's own manager window is one pixel wide.
            if attributes and attributes.map_state == IS_VIEWABLE and attributes.width > 2 and attributes.height > 2:
                print(window, attributes.width, attributes.height)
                return
        return
    window = desktop.root if arguments[0] == "root" else int(arguments[0])
    if command == "resize":
        desktop.resize(window, int(arguments[1]), int(arguments[2]))
    elif command == "focus":
        desktop.focus(window)
    elif command == "close":
        desktop.send_delete(window)
    else:
        raise SystemExit(f"window.py: unknown command {command}")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2:])
