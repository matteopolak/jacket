#!/usr/bin/env python3
"""Fetch Markus Kuhn's UTF-8 decoder stress test and write its cases with the expected decoding.

They go to `target/utf8-conformance/`, where `stdlib/Extensions/Text/tests/utf8-conformance.jai` reads them.
`tools/portable/build_portable.py data` runs this too.

The test file is CC BY 4.0 (its header says so) and is kept unchanged as `UTF-8-test.txt`. `cases.txt` has one
line per test sequence of that file: `id`, the bytes in hex, `1` if the bytes are strictly valid UTF-8 else `0`,
and the code points that decoding gives, in hex, with each maximal subpart of an invalid sequence replaced by
U+FFFD (the Unicode Standard's practice, also the WHATWG Encoding Standard's). The expected values come from
Python's UTF-8 decoder, which follows that practice.

Example: PYTHONPATH=tools python3 tools/utf8_conformance/fetch.py
"""
from __future__ import annotations

import re
from pathlib import Path

from repo_output import output_dir
from toolkit.download import pinned

URL = "https://www.cl.cam.ac.uk/~mgk25/ucs/examples/UTF-8-test.txt"
SHA256 = "b51cfe9a8d2689c90b10a13a3624092d546e0837c6ff835b6e5d713c5749c8c6"

HEADER = re.compile(rb"^(\d+(?:\.\d+)*)\s")


def sequences(text: bytes) -> list[tuple[str, bytes]]:
    """The tested byte sequences with their ids, in file order.

    A test is a numbered line that holds a quoted sequence, or a numbered heading followed by an indented
    quoted block (3.2.x and 3.4), whose lines wrap after the space the file puts behind every byte.
    """
    lines = text.split(b"\n")
    start = next(i for i, line in enumerate(lines) if line.startswith(b"Here come the tests"))
    found: list[tuple[str, bytes]] = []
    heading = ""
    block: list[bytes] | None = None
    for line in lines[start:] + [b"9 end"]:
        body = line.rstrip(b" ")
        body = body[:-1].rstrip(b" ") if body.endswith(b"|") else body
        header = HEADER.match(line)
        if block is not None:
            quoted = body.startswith(b" ") and (bool(block) or body.lstrip(b" ").startswith(b'"'))
            if quoted:
                piece = body.lstrip(b" ").removeprefix(b'"')
                if piece.endswith(b'"'):
                    block.append(piece[:-1])
                    found.append((heading, b"".join(block)))
                    block = None
                else:
                    block.append(piece + b" ")
                continue
            if not header:
                continue
            block = None
        if not header:
            continue
        if b'"' in body:
            first, last = body.index(b'"'), body.rindex(b'"')
            if last > first:
                found.append((header.group(1).decode(), body[first + 1 : last]))
        else:
            heading = header.group(1).decode()
            block = []
    return found


def fetch() -> Path:
    """Verify and keep the test file, and write `cases.txt` next to it."""
    source = pinned(URL, SHA256, "utf8-conformance/UTF-8-test.txt")
    target = output_dir("utf8-conformance")
    target.mkdir(parents=True, exist_ok=True)
    data = source.read_bytes()
    (target / "UTF-8-test.txt").write_bytes(data)
    cases = [("1", data.split(b"\n")[64][data.split(b"\n")[64].index(b'"') + 1 : data.split(b"\n")[64].rindex(b'"')])]
    cases += sequences(data)
    seen = set()
    out = []
    for name, raw in cases:
        if name in seen:
            continue
        seen.add(name)
        try:
            raw.decode("utf-8")
            strict = 1
        except UnicodeDecodeError:
            strict = 0
        points = ",".join(f"{ord(c):x}" for c in raw.decode("utf-8", errors="replace"))
        out.append(f"{name} {raw.hex() or '-'} {strict} {points or '-'}\n")
    (target / "cases.txt").write_text("".join(out), encoding="ascii")
    return target


if __name__ == "__main__":
    print(fetch())
