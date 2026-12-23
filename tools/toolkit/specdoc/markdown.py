"""The Markdown the spec pages and the wiki pages share: fenced code, inline code, headings and their anchors, first sentences."""

import re
from collections.abc import Callable, Iterator
from dataclasses import dataclass

OPEN_FENCE = re.compile(r"^(\s*)(`{3,}|~{3,})(.*)$")
HEADING = re.compile(r"^(#{1,6})\s+(.*?)\s*#*\s*$")
CODE_SPAN = re.compile(r"(`+)(?:.+?)(?<!`)\1(?!`)")


def fenced_lines(text: str) -> Iterator[tuple[str, bool]]:
    """Each line of `text` without its line break, and whether it is part of a fenced code block (the fences included)."""
    fence = None
    for line in text.split("\n"):
        if fence is not None:
            yield line, True
            stripped = line.strip()
            if stripped.startswith(fence[0] * len(fence)) and not stripped.strip(fence[0]):
                fence = None
            continue
        opened = OPEN_FENCE.match(line)
        if opened:
            fence = opened.group(2)
            yield line, True
        else:
            yield line, False


def map_prose(line: str, change: Callable[[str], str]) -> str:
    """`change(line)` with every inline code span set aside, so `change` never sees one."""
    spans: list[str] = []

    def hide(match: re.Match[str]) -> str:
        spans.append(match.group(0))
        return f"\x00{len(spans) - 1}\x00"

    out = change(CODE_SPAN.sub(hide, line))
    return re.sub(r"\x00(\d+)\x00", lambda m: spans[int(m.group(1))], out)


def plain(heading: str) -> str:
    """A heading without its Markdown: no backticks, and a link is its text."""
    heading = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading)
    return heading.replace("`", "").strip()


def anchor(heading: str) -> str:
    """The `#fragment` GitHub gives a heading: lower case, punctuation dropped, spaces as dashes."""
    return re.sub(r"[^\w\- ]", "", heading.strip().lower()).replace(" ", "-")


def first_paragraph(text: str) -> str:
    """The first paragraph after the title, on one line: prose only, no heading, list, table, quote or fence."""
    lines: list[str] = []
    for line, code in fenced_lines(text):
        if code or line.startswith(("#", ">", "|", "- ", "* ", "<")):
            if lines:
                break
            continue
        if not line.strip():
            if lines:
                break
            continue
        lines.append(line.strip())
    return " ".join(lines)


SENTENCE_END = re.compile(r"(?<![A-Za-z]\.[a-z])(?<!e\.g)(?<!i\.e)(?<!vs)[.!?](?=\s+[A-Z`\[(]|$)")


def sentences(paragraph: str) -> list[str]:
    """The sentences of `paragraph`, in order."""
    paragraph = " ".join(paragraph.split())
    ends = [match.end() for match in SENTENCE_END.finditer(paragraph)]
    if not ends or ends[-1] != len(paragraph):
        ends.append(len(paragraph))
    return [paragraph[start:end].strip() for start, end in zip([0, *ends], ends)]


def shorten(sentence: str, limit: int = 200) -> str:
    """`sentence`, cut at a word (with `...`) when it is longer than `limit`."""
    if len(sentence) <= limit:
        return sentence
    return sentence[:limit].rsplit(" ", 1)[0].rstrip(",;:") + "..."


def first_sentence(paragraph: str) -> str:
    """The first sentence of `paragraph`, shortened when it is long."""
    return shorten(sentences(paragraph)[0])


@dataclass(frozen=True)
class Heading:
    """A heading of a page: its level, its text as written and as plain text, its unique anchor, and its line."""

    level: int
    text: str
    title: str
    anchor: str
    line: int


def headings(text: str) -> list[Heading]:
    """The headings of `text` outside code, each with the anchor GitHub gives it: a repeated heading gets `-1`, `-2`, ..."""
    found: list[Heading] = []
    seen: dict[str, int] = {}
    for number, (line, code) in enumerate(fenced_lines(text)):
        match = None if code else HEADING.match(line)
        if not match:
            continue
        title = plain(match.group(2))
        base = anchor(title)
        count = seen.get(base, 0)
        seen[base] = count + 1
        found.append(Heading(len(match.group(1)), match.group(2), title, base if count == 0 else f"{base}-{count}", number))
    return found
