"""Shared plumbing of the generators that emit checked-in Jai: arguments and formatting.

Every generated file goes through the repository formatter (<cargo target>/jaifmt, built from
jaifmt/main.jai), so the checked-in text is exactly what `--check` recomputes.
"""

import argparse
from pathlib import Path
import subprocess
from toolkit.repo import ROOT, jaifmt_path

DEFAULT_FORMATTER = jaifmt_path()


def generator_parser(description):
    """An argument parser with the --formatter and --check options every generator takes."""
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("--formatter", type=Path, default=DEFAULT_FORMATTER,
                        help="repository jaifmt built from source (default: <cargo target>/jaifmt)")
    parser.add_argument("--check", action="store_true",
                        help="fail if a checked-in file differs from the output instead of writing it")
    return parser


def write_or_check(path, text, check=False):
    """Write `text` to `path`, or with `check` exit if `path` holds something else."""
    path = Path(path).resolve()
    if check:
        if not path.is_file() or path.read_text(encoding="utf-8") != text:
            shown = path.relative_to(ROOT) if path.is_relative_to(ROOT) else path
            raise SystemExit(f"stale generated source: {shown}")
    else:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")


def split_comment(line):
    """(code, comment) of a line; `comment` is the trailing `// ...` outside any string, or ''."""
    quoted = False
    for index, char in enumerate(line):
        if char == '"' and line[index - 1:index] != "\\":
            quoted = not quoted
        elif not quoted and line.startswith(" // ", index):
            return line[:index].rstrip(), line[index:]
    return line.rstrip(), ""


def comment_slots(text):
    """Map (code line, occurrence) to (comment lines above it, trailing comment) for every code line of `text`."""
    slots, seen, above = {}, {}, []
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("//"):
            above.append(line)
            continue
        if stripped:
            code, trailing = split_comment(line)
            count = seen[code.strip()] = seen.get(code.strip(), 0) + 1
            slots[code.strip(), count] = (above, trailing)
        above = []
    return slots


def keep_comments(old, new):
    """`new` with the comments `old` has on lines that `new` also has, so doc comments written in a generated
    file survive regeneration. A line is matched by its code and how many equal lines precede it."""
    slots, seen, above, out = comment_slots(old), {}, [], []
    for line in new.splitlines():
        stripped = line.strip()
        if stripped.startswith("//"):
            above.append(line)
            continue
        if not stripped:
            out += above + [line]
            above = []
            continue
        code, trailing = split_comment(line)
        count = seen[code.strip()] = seen.get(code.strip(), 0) + 1
        old_above, old_trailing = slots.get((code.strip(), count), ([], ""))
        if old_above and (not above or old_above[-len(above):] == above):
            above = old_above
        out += above + [code + (trailing or old_trailing)]
        above = []
    return "\n".join(out + above) + "\n"


def emit_generated(path, source, formatter=DEFAULT_FORMATTER, check=False, keep_doc_comments=False):
    """Format `source` and write it to `path`, or with `check` exit if `path` differs.

    With `keep_doc_comments`, comments in the checked-in file that sit on lines the output also has are kept,
    for generated files whose declarations carry hand-written documentation."""
    formatter = Path(formatter).resolve(strict=True)
    command = [str(formatter), "--stdin", "--config", str(ROOT / "jacket.toml")]
    formatted = subprocess.run(command, input=source, text=True, capture_output=True, check=True, encoding="utf-8").stdout
    repeated = subprocess.run(command, input=formatted, text=True, capture_output=True, check=True, encoding="utf-8").stdout
    if repeated != formatted:
        raise ValueError(f"repository formatter is not idempotent for {path}")
    if keep_doc_comments and Path(path).is_file():
        formatted = keep_comments(Path(path).read_text(encoding="utf-8"), formatted)
    write_or_check(path, formatted, check)


def literal(data: bytes) -> str:
    out = ['"']

    for b in data:
        c = chr(b)

        if c == '"':
            out.append('\\"')
        elif c == "\\":
            out.append("\\\\")
        elif 0x20 <= b < 0x7F and c != "%":
            out.append(c)
        else:
            out.append("\\x%02x" % b)

    out.append('"')

    return "".join(out)
