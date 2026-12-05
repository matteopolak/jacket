#!/usr/bin/env python3
"""List the parameters of standard library procedures that no public call passes.

    PYTHONPATH=tools python3 tools/sources/parameters.py --references refs/references.jsonl --stdlib stdlib

  references  the `references.jsonl` of tools/corpus/stdlib_references.py: one row per use, and for a call
              the names of the parameters it passed an argument for (`passed`);
  stdlib      the standard library folder the rows' `declared_file` and `declared_line` point into.

A procedure is checked when public code calls it at least once. Each parameter is then counted by how many of
those calls pass it. A parameter with a default value that no call passes is unused: removing it changes
nothing a public caller can see. A parameter without a default is always passed, so it never shows up.

Prints one line per procedure with unused parameters, `Module.name(parameter, ...)`. With `--out` the whole
table is written as JSON lines (`module`, `name`, `declared_file`, `declared_line`, `calls`, `parameters`).
"""
from __future__ import annotations

import argparse
import json
import sys
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path


@dataclass
class Parameter:
    name: str
    has_default: bool


def split_top_level(text: str, separator: str) -> list[str]:
    """Split `text` at `separator` where no bracket, brace, parenthesis or string is open."""
    parts: list[str] = []
    depth = 0
    quoted = False
    start = 0
    index = 0

    while index < len(text):
        c = text[index]

        if quoted:
            if c == "\\":
                index += 1
            elif c == '"':
                quoted = False
        elif c == '"':
            quoted = True
        elif c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
        elif c == separator and depth == 0:
            parts.append(text[start:index])
            start = index + 1

        index += 1

    parts.append(text[start:])

    return parts


def header_parameters(source: str, line: int) -> list[Parameter] | None:
    """The parameters of the procedure whose declaration starts on 1-based `line` of `source`, or None."""
    lines = source.splitlines()

    if not 1 <= line <= len(lines):
        return None

    text = "\n".join(lines[line - 1 : line + 40])
    marker = text.find("::")

    if marker < 0 or marker > len(lines[line - 1]):
        return None

    opening = text.find("(", marker)

    if opening < 0 or text[marker + 2 : opening].strip() not in ("", "inline", "#no_inline"):
        return None

    depth = 0
    quoted = False

    for index in range(opening, len(text)):
        c = text[index]

        if quoted:
            quoted = c != '"'
        elif c == '"':
            quoted = True
        elif c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1

            if depth == 0:
                return parse_parameters(text[opening + 1 : index])

    return None


def parse_parameters(text: str) -> list[Parameter]:
    """`a: int, b := 3, using c: *T` to its parameters; a `..` marks a variadic one, which has no default."""
    parameters = []

    for chunk in split_top_level(text, ","):
        chunk = chunk.strip()

        if not chunk:
            continue

        if chunk.startswith("using "):
            chunk = chunk[len("using ") :].strip()

        name = chunk.lstrip("$").split(":", 1)[0].strip()
        rest = chunk.split(":", 1)[1] if ":" in chunk else ""

        parameters.append(Parameter(name, "=" in rest))

    return parameters


def collect(references: Path, stdlib: Path) -> list[dict]:
    calls: dict[tuple, int] = defaultdict(int)
    passes: dict[tuple, dict[str, int]] = defaultdict(lambda: defaultdict(int))

    with references.open() as rows:
        for row in rows:
            row = json.loads(row)

            if row.get("kind") != "procedure" or "passed" not in row:
                continue

            key = (row["module"], row["name"], row["declared_file"], row["declared_line"])
            calls[key] += 1

            for name in row["passed"] or []:
                passes[key][name] += 1

    sources: dict[str, str | None] = {}
    table = []

    for key in sorted(calls):
        module, name, declared_file, declared_line = key

        if declared_file not in sources:
            path = stdlib / declared_file
            sources[declared_file] = path.read_text() if path.is_file() else None

        source = sources[declared_file]
        parameters = header_parameters(source, declared_line) if source else None

        if parameters is None:
            continue

        table.append(
            {
                "module": module,
                "name": name,
                "declared_file": declared_file,
                "declared_line": declared_line,
                "calls": calls[key],
                "parameters": [
                    {"name": p.name, "default": p.has_default, "passed": passes[key].get(p.name, 0)}
                    for p in parameters
                ],
            }
        )

    return table


def unused(entry: dict) -> list[str]:
    return [p["name"] for p in entry["parameters"] if p["default"] and p["passed"] == 0]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--references", type=Path, required=True)
    parser.add_argument("--stdlib", type=Path, default=Path("stdlib"))
    parser.add_argument("--out", type=Path)
    args = parser.parse_args(argv)
    table = collect(args.references, args.stdlib)

    if args.out:
        args.out.write_text("".join(json.dumps(entry) + "\n" for entry in table))

    for entry in table:
        names = unused(entry)

        if names:
            print(f"{entry['module']}.{entry['name']}({', '.join(names)})")

    return 0


if __name__ == "__main__":
    sys.exit(main())
