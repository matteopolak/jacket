"""Helpers shared by the scripts under tools/ (repo root, hashing, checked subprocess runs).

Import them folder-qualified (`from toolkit.hashing import sha256_file`). Standard library only.

Importing `toolkit` stops with an install hint on a Python older than 3.11, which the scripts need (`tomllib`, the
typing and exception features): a script imports it before `tomllib`, so the stop comes first.
"""

import sys

MINIMUM_PYTHON = (3, 11)


def require_python(found=None, minimum=MINIMUM_PYTHON):
    """Exits with what to install when the interpreter `found` (default: this one) is older than `minimum`.

    >>> require_python((3, 12, 1))
    >>> require_python((3, 10, 12))
    Traceback (most recent call last):
    SystemExit: ...
    """
    found = tuple(found or sys.version_info[:3])

    if found >= minimum:
        return

    wanted = ".".join(map(str, minimum))
    raise SystemExit(
        f"jacket's scripts need Python {wanted} or newer (CI pins 3.14 in .github/pins.json), "
        f"and this is Python {'.'.join(map(str, found))}.\n"
        "Install a newer one and run the script with it (python3.14 tools/...): "
        "`brew install python@3.14` on macOS, `uv python install 3.14` or the deadsnakes PPA on Ubuntu 22.04 "
        "(Ubuntu 24.04 has `apt install python3.12`), `winget install Python.Python.3.14` on Windows."
    )


require_python()
