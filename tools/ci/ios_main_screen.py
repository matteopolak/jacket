#!/usr/bin/env python3
"""Print the `--display` of `simctl io` that is an iPhone simulator's main screen.

    xcrun simctl io UDID enumerate | python3 tools/ci/ios_main_screen.py

`simctl io UDID enumerate` lists the screens of a booted simulator. An iPhone with one built-in screen has it under the
name `internal`, in every Xcode. A folding iPhone has several, and its main one is named `primary`. When the list holds
neither, the script prints the screens it found and exits 1.
"""
from __future__ import annotations

import re
import sys


def connected_screens(text: str) -> list[dict[str, str]]:
    """The fields of each screen under `Connected Screens:`.

    >>> connected_screens('''    Connected Screens:
    ...     (1) LCD:
    ...         Screen ID: 1
    ...         Name: LCD
    ...         Screen Type: Integrated
    ...
    ... Port:
    ...     Class: Audio
    ... ''')
    [{'Screen ID': '1', 'Name': 'LCD', 'Screen Type': 'Integrated'}]
    """
    screens: list[dict[str, str]] = []
    inside = False
    for line in text.splitlines():
        if line.strip() == "Connected Screens:":
            inside = True
        elif not line.strip():
            inside = False
        elif inside and re.match(r"\s+\(\d+\) .*:$", line):
            screens.append({})
        elif inside and screens and ":" in line:
            key, _, value = line.strip().partition(": ")
            screens[-1][key] = value
    return screens


def main_screen(screens: list[dict[str, str]]) -> str | None:
    """The name `simctl` takes for the main screen, or None when the list does not say which it is.

    >>> main_screen([{'Name': 'LCD', 'Screen Type': 'Integrated'}, {'Name': 'TVOut', 'Screen Type': 'TVOut'}])
    'internal'
    """
    if any(screen.get("Name") == "primary" for screen in screens):
        return "primary"
    integrated = [screen for screen in screens if screen.get("Screen Type") == "Integrated"]
    return "internal" if len(integrated) == 1 else None


def main() -> int:
    screens = connected_screens(sys.stdin.read())
    display = main_screen(screens)
    if display is None:
        print("error: cannot tell which screen of the simulator is its main one; it lists:", file=sys.stderr)
        for screen in screens or [{"no screens": ""}]:
            print("  " + ", ".join(f"{key}: {value}".rstrip(": ") for key, value in screen.items()), file=sys.stderr)
        return 1
    print(display)
    return 0


if __name__ == "__main__":
    sys.exit(main())
