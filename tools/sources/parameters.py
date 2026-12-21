#!/usr/bin/env python3
"""List the parameters of standard library procedures that no public call passes.

    python3 tools/sources/parameters.py --references refs/references.jsonl --stdlib stdlib \\
        --corpus /path/to/corpus

  references  the `references.jsonl` of tools/corpus/stdlib_references.py: one row per use, and for a call
              the names of the parameters it passed an argument for (`passed`);
  stdlib      the standard library folder the rows' `declared_file` and `declared_line` point into;
  corpus      optional folder of public code. The references only cover code that compiles, so every
              `.jai` file under it is also scanned as text: a call `name(...)` passes the parameter `p`
              when an argument reads `p = ...` or when it has more unnamed arguments than `p` has a position.
              The scan does not resolve names, so a same-named procedure elsewhere counts too, which
              keeps a parameter that is only possibly used.

A procedure is checked when public code calls it at least once. Each parameter is then counted by how many of
those calls pass it. A parameter with a default value that no call passes is unused: removing it changes
nothing a public caller can see. A parameter without a default is always passed, so it never shows up.

Prints one line per procedure with unused parameters, `Module.name(parameter, ...)`. With `--out` the whole
table is written as JSON lines (`module`, `name`, `declared_file`, `declared_line`, `calls`, `parameters`).
"""
from __future__ import annotations

import argparse
import json
import re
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


CALL = re.compile(r"([A-Za-z_]\w*)[ \t\r\n]*\(")
NAMED_ARGUMENT = re.compile(r"\s*([A-Za-z_]\w*)\s*=(?!=)")
HERE_STRING = re.compile(r"#string[ \t]+([A-Za-z_]\w*)")


def blank_comments_and_strings(text: str) -> str:
    """`text` with comments and the insides of strings (including `#string` blocks) replaced by spaces.

    Newlines and quotes stay, so offsets and line structure are unchanged and an argument list written
    over several lines still splits at the right commas.
    """
    out: list[str] = []
    index = 0
    size = len(text)

    def blank(chunk: str) -> str:
        return "".join(c if c == "\n" else " " for c in chunk)

    while index < size:
        c = text[index]
        two = text[index : index + 2]

        if two == "//":
            end = text.find("\n", index)
            end = size if end < 0 else end
            out.append(blank(text[index:end]))
            index = end
        elif two == "/*":
            depth = 1
            end = index + 2

            while end < size and depth:
                if text.startswith("/*", end):
                    depth += 1
                    end += 2
                elif text.startswith("*/", end):
                    depth -= 1
                    end += 2
                else:
                    end += 1

            out.append(blank(text[index:end]))
            index = end
        elif c == '"':
            end = index + 1

            while end < size and text[end] != '"':
                end += 2 if text[end] == "\\" else 1

            end = min(end, size - 1)
            out.append('"' + blank(text[index + 1 : end]) + '"')
            index = end + 1
        elif c == "#" and (here := HERE_STRING.match(text, index)):
            delimiter = here.group(1)
            line_end = text.find("\n", here.end())
            body_end = text.find(delimiter, line_end if line_end >= 0 else size)
            end = size if body_end < 0 else body_end + len(delimiter)
            out.append(text[index : here.end()] + blank(text[here.end() : end]))
            index = end
        else:
            out.append(c)
            index += 1

    return "".join(out)


def call_arguments(text: str, names: set[str]) -> list[tuple[str, list[str]]]:
    """Every call `name(...)` in Jai `text` whose name is in `names`, with its top-level arguments.

    Calls nested in an argument list are found too. `name :: (` is a declaration, not a call, and is skipped.
    """
    clean = blank_comments_and_strings(text)
    calls = []

    for match in CALL.finditer(clean):
        name = match.group(1)

        if name not in names:
            continue

        opening = match.end() - 1
        depth = 0
        end = None

        for index in range(opening, len(clean)):
            c = clean[index]

            if c in "([{":
                depth += 1
            elif c in ")]}":
                depth -= 1

                if depth == 0:
                    end = index
                    break

        if end is None:
            continue

        arguments = [a for a in split_top_level(clean[opening + 1 : end], ",") if a.strip()]
        calls.append((name, arguments))

    return calls


def scan_corpus(folder: Path, names: set[str]) -> dict[str, list[list[str]]]:
    """The argument lists of every call to a procedure in `names` found in the `.jai` files under `folder`."""
    found: dict[str, list[list[str]]] = defaultdict(list)

    for path in sorted(folder.rglob("*.jai")):
        try:
            text = path.read_text(errors="replace", encoding="utf-8")
        except OSError:
            continue

        for name, arguments in call_arguments(text, names):
            found[name].append(arguments)

    return found


def textual_passes(parameters: list[Parameter], calls: list[list[str]]) -> dict[str, int]:
    """For each parameter, the calls in `calls` that name it or have an unnamed argument at its position."""
    passes: dict[str, int] = defaultdict(int)

    for arguments in calls:
        named = {m.group(1) for a in arguments if (m := NAMED_ARGUMENT.match(a))}
        positional = sum(1 for a in arguments if not NAMED_ARGUMENT.match(a))

        for position, parameter in enumerate(parameters):
            if parameter.name in named or positional > position:
                passes[parameter.name] += 1

    return passes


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


def collect(references: Path, stdlib: Path, corpus: Path | None = None) -> list[dict]:
    calls: dict[tuple, int] = defaultdict(int)
    passes: dict[tuple, dict[str, int]] = defaultdict(lambda: defaultdict(int))

    with references.open(encoding="utf-8") as rows:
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
    scanned = scan_corpus(corpus, {key[1] for key in calls}) if corpus else {}

    for key in sorted(calls):
        module, name, declared_file, declared_line = key

        if declared_file not in sources:
            path = stdlib / declared_file
            sources[declared_file] = path.read_text(encoding="utf-8") if path.is_file() else None

        source = sources[declared_file]
        parameters = header_parameters(source, declared_line) if source else None

        if parameters is None:
            continue

        text_passes = textual_passes(parameters, scanned.get(name, []))

        table.append(
            {
                "module": module,
                "name": name,
                "declared_file": declared_file,
                "declared_line": declared_line,
                "calls": calls[key],
                "parameters": [
                    {"name": p.name, "default": p.has_default, "passed": passes[key].get(p.name, 0), "scanned": text_passes.get(p.name, 0)}
                    for p in parameters
                ],
            }
        )

    return table


def unused(entry: dict) -> list[str]:
    return [p["name"] for p in entry["parameters"] if p["default"] and p["passed"] == 0 and p.get("scanned", 0) == 0]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--references", type=Path, required=True)
    parser.add_argument("--stdlib", type=Path, default=Path("stdlib"))
    parser.add_argument("--corpus", type=Path)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args(argv)
    table = collect(args.references, args.stdlib, args.corpus)

    if args.out:
        args.out.write_text("".join(json.dumps(entry) + "\n" for entry in table), encoding="utf-8")

    for entry in table:
        names = unused(entry)

        if names:
            print(f"{entry['module']}.{entry['name']}({', '.join(names)})")

    return 0


if __name__ == "__main__":
    sys.exit(main())
