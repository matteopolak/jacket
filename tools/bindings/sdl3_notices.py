"""The licence notices that go with the SDL3 bindings and the native library built from the pinned source.

`header_notices` collects the licence comment each public header starts with; the bindings translate those headers.
`native_notices` collects the copyright and licence comments of the library's own sources, which the packaged library
carries. `tools/bindings/generator/generate.py` writes `NOTICES.txt` and `THIRD-PARTY-NOTICES.txt` from them, and
`sdl3_native.py` writes the second into the package. Docs: docs/extensions/sdl3.md.
"""

import re


def header_notices(source):
    """The text of `NOTICES.txt`: the opening comment of every header in `source/include/SDL3`, in name order."""
    notices = []
    for header in sorted((source / "include/SDL3").glob("*.h")):
        match = re.match(r"/\*.*?\*/", header.read_text(encoding="utf-8"), re.S)
        if match:
            notices.append(header.name + "\n" + match[0])
    return (
        "Original notices from pinned SDL3 public headers; translations are altered source.\n\n"
        + "\n\n".join(notices)
        + "\n"
    )


def native_notices(source):
    """The text of `THIRD-PARTY-NOTICES.txt`: each licence comment in `source/src`, with the files that hold it.

    Files are visited in the order of their path components, compared as written (not case-folded), so the text is
    the same on every host.
    """
    notices = {}
    for path in sorted(
        (source / "src").rglob("*"), key=lambda p: p.relative_to(source).parts
    ):
        if path.suffix not in {".c", ".h", ".cpp", ".m", ".mm"}:
            continue
        for comment in re.findall(r"/\*.*?\*/", path.read_text(encoding="utf-8"), re.S):
            if re.search(
                r"copyright|permission to|license|public domain", comment, re.I
            ):
                notices.setdefault(comment, []).append(path.relative_to(source).as_posix())
    return (
        "Original notices from pinned SDL3 native sources (including optional backends).\nHIDAPI is used under its BSD-style license.\n\n"
        + "\n\n".join(
            ", ".join(paths) + "\n" + comment for comment, paths in notices.items()
        )
        + "\n"
    )
