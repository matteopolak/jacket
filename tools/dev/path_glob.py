"""The path patterns of `jacket.toml` (`exclude`), in Python, for the tools that run without jailint.

The syntax and the cases are those of `crates/jacket-config/src/pattern.rs`: `tests/glob/cases.txt` holds
the cases that Rust, Jai and this module all run.

>>> matches("tests/lint/**", "tests/lint/double_free/bad.jai")
True
>>> matches("*.jai", "dir/a.jai")
False
"""
from __future__ import annotations

import re


def _convert(pattern: str, at: int, in_braces: bool) -> tuple[str, int]:
    """The regex for `pattern` from `at` to the end, or in braces to the `,` or `}` that ends this alternative."""
    out: list[str] = []
    while at < len(pattern):
        c = pattern[at]
        if in_braces and c in ",}":
            break
        if c == "\\" and at + 1 < len(pattern):
            out.append(re.escape(pattern[at + 1]))
            at += 2
        elif pattern.startswith("**/", at):
            out.append("(?:.*/)?")
            at += 3
        elif pattern.startswith("**", at):
            out.append(".*")
            at += 2
        elif c == "*":
            out.append("[^/]*")
            at += 1
        elif c == "?":
            out.append("[^/]")
            at += 1
        elif c == "[":
            end = pattern.find("]", at + 2)
            if end < 0:
                raise ValueError(f"unclosed `[` in {pattern!r}")
            body = pattern[at + 1:end]
            negated = body[:1] in ("!", "^")
            body = body[1:] if negated else body
            body = body.replace("\\", "\\\\").replace("[", "\\[")
            out.append(f"[^/{body}]" if negated else f"(?!/)[{body}]")
            at = end + 1
        elif c == "{":
            alternatives = []
            at += 1
            while True:
                part, at = _convert(pattern, at, True)
                alternatives.append(part)
                if at >= len(pattern):
                    raise ValueError(f"unclosed `{{` in {pattern!r}")
                at += 1
                if pattern[at - 1] == "}":
                    break
            out.append("(?:" + "|".join(alternatives) + ")")
        else:
            out.append(re.escape(c))
            at += 1
    return "".join(out), at


def compile_pattern(pattern: str) -> re.Pattern[str] | None:
    """The pattern as a regex over a whole path, or None for the empty pattern, which matches nothing."""
    pattern = pattern.rstrip("/")
    if not pattern:
        return None
    text, _ = _convert(pattern, 0, False)
    return re.compile(text, re.DOTALL)


def matches(pattern: str, path: str) -> bool:
    """Whether `pattern` matches `path`, or a folder that holds it."""
    compiled = compile_pattern(pattern)
    if compiled is None:
        return False
    parts = path.split("/")
    return any(compiled.fullmatch("/".join(parts[:n])) for n in range(1, len(parts) + 1))
