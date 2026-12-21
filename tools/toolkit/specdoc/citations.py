"""Citations of the language spec as numbered references, by the rules of crates/jaic-syntax/src/citations.rs.

A page of docs/spec cites with numbers: `rule text.[1][2]` in the text, and at the end of the page one line per
number, `[1]: @key location`. The key names a source of docs/sources/{code,videos,posts,specs}.md and the location
is the place in it:

  code    https://github.com/<repo>/blob/<commit>/<path>#L<line>
  video   the video at the second the location starts (a range: its start)
  post    the post's page (also a spec's)

Numbers run through the page in order of first appearance, and one source and place has one number. The model that
writes a page (tools/spec/write_spec.py) uses the inline form `Text. [@key, location]`; `to_numbered` and
`to_inline` convert between the two. `split_references` reads a page, `reference_problems` checks its numbering and
`link_references` replaces each number with what a published page shows.
"""

import re
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

from toolkit.specdoc.markdown import fenced_lines, map_prose

INLINE = re.compile(r"[ \t]*\[@([^\]\s,][^\]]*)\]")
MARKER = re.compile(r"\[(\d+)\](?!\()")
DEFINITION = re.compile(r"^\[(\d+)\]: @(\S+)(?:[ \t]+(\S.*?))?[ \t]*$")
ESCAPED = " ()<>#?%[]\""
CATALOGUE_FILES = ("code", "videos", "posts", "specs")


class CitationError(Exception):
    """A citation names a key the catalogue does not have."""


@dataclass(frozen=True)
class Entry:
    kind: str  # code, video or page
    url: str
    commit: str | None = None
    title: str = ""
    author: str = ""
    date: str = ""


class Catalogue:
    """The `## key` sections of the source catalogue: the first `http` line is the URL, a `Commit:` line the commit,
    the first other line the title, and `Author:` and `Date:` lines who and when."""

    def __init__(self, code: str, videos: str, posts: str, specs: str):
        self.entries: dict[str, Entry] = {}
        for kind, text in (("code", code), ("video", videos), ("page", posts), ("page", specs)):
            self._parse(kind, text)

    @classmethod
    def read(cls, sources: Path) -> "Catalogue":
        """The catalogue of a `docs/sources` folder."""
        return cls(*(sources.joinpath(f"{name}.md").read_text(encoding="utf-8") for name in CATALOGUE_FILES))

    def _parse(self, kind: str, text: str) -> None:
        key = url = commit = title = author = date = None

        def flush() -> None:
            if key is not None and url is not None:
                self.entries[key] = Entry(kind, url, commit, title or "", author or "", date or "")

        for line in text.splitlines():
            if line.startswith("## "):
                flush()
                key, url, commit, title, author, date = line[3:].strip(), None, None, None, None, None
            elif key is None:
                continue
            elif url is None and line.startswith(("https://", "http://")):
                url = line.strip()
            elif line.startswith("Commit:"):
                commit = line[len("Commit:") :].strip()
            elif line.startswith("Author:"):
                author = line[len("Author:") :].strip()
            elif line.startswith("Date:"):
                date = line[len("Date:") :].strip()
            elif title is None and url is None and line.strip():
                title = line.strip()
        flush()

    def url(self, key: str, location: str | None) -> str | None:
        """Where `key` points at `location` (`path:line`, `h:mm:ss`, or nothing); `None` for a key not in the catalogue."""
        entry = self.entries.get(key)
        if entry is None:
            return None
        location = (location or "").strip()
        if entry.kind == "code" and location:
            return code_url(entry, location)
        if entry.kind == "video" and location:
            return video_url(entry.url, location)
        return entry.url

    def label(self, key: str, location: str | None) -> str:
        """What a reference to `key` at `location` reads as: the source's title, who made it and when, and the place in it."""
        entry = self.entries[key]
        location = (location or "").strip()
        if entry.kind == "code":
            return f"{key}, {location}" if location else key
        text = entry.title or key
        by = ", ".join(part for part in (entry.author, entry.date[:4] if entry.date else "") if part)
        if by:
            text += f" ({by})"
        if location:
            text += f", at {location}" if entry.kind == "video" else f", line {location}"
        return text


def code_url(entry: Entry, location: str) -> str:
    """`path:line` in a repository at its catalogued commit, as the forge shows a line of a file."""
    path, line = location, None
    head, colon, tail = location.rpartition(":")
    if colon and tail.isascii() and tail.isdigit():
        path, line = head, tail
    if entry.commit is None:
        return entry.url
    base = entry.url.rstrip("/")
    path = escape_path(path.lstrip("/"))
    if base.startswith("https://gitlab.com/"):
        file = f"{base}/-/blob/{entry.commit}/{path}"
    elif base.startswith("https://codeberg.org/"):
        file = f"{base}/src/commit/{entry.commit}/{path}"
    elif base.startswith("https://github.com/"):
        file = f"{base}/blob/{entry.commit}/{path}"
    else:
        return entry.url
    return f"{file}#L{line}" if line else file


def escape_path(path: str) -> str:
    """A file path as a URL path: characters that would end or break the link are escaped, byte by byte."""
    return "".join("".join(f"%{b:02X}" for b in c.encode()) if c in ESCAPED else c for c in path)


def video_url(url: str, location: str) -> str:
    """A YouTube video at the time `location` starts at (`1:02:03`, `5:07`, or a range)."""
    start = re.split(r"[-–]", location)[0].strip()
    seconds = 0
    for part in start.split(":"):
        if not (part.isascii() and part.isdigit()):
            return url
        seconds = seconds * 60 + int(part)
    if "youtube.com/" not in url and "youtu.be/" not in url:
        return url
    return f"{url}{'&' if '?' in url else '?'}t={seconds}s"


@dataclass(frozen=True)
class Reference:
    """One numbered reference of a page: where it points, and what it reads as."""

    number: int
    key: str
    location: str
    url: str
    label: str


@dataclass(frozen=True)
class Cite:
    """What a number of a page stands for: a source key and a place in it (empty for a post or a page)."""

    key: str
    location: str = ""

    def inline(self) -> str:
        """`[@key, location]`, the form the model writes."""
        return f"[@{self.key}, {self.location}]" if self.location else f"[@{self.key}]"

    def definition(self, number: int) -> str:
        """`[number]: @key location`, the line at the end of a page."""
        return f"[{number}]: @{self.key}" + (f" {self.location}" if self.location else "")


@dataclass
class Parsed:
    """A page split into its text and its reference lines: `(number, cite, line)`, with the line one-based."""

    body: str
    entries: list[tuple[int, Cite, int]]

    @property
    def cites(self) -> dict[int, Cite]:
        return {number: cite for number, cite, _ in self.entries}


def split_references(text: str) -> Parsed:
    """`text` without the lines `[n]: @key location` that end it, and those lines."""
    lines = text.replace("\r\n", "\n").split("\n")
    end = len(lines)
    while end and not lines[end - 1].strip():
        end -= 1
    start = end
    while start and DEFINITION.match(lines[start - 1]):
        start -= 1
    entries = []
    for at in range(start, end):
        found = DEFINITION.match(lines[at])
        assert found is not None
        entries.append((int(found.group(1)), Cite(found.group(2), (found.group(3) or "").strip()), at + 1))
    body = "\n".join(lines[:start]).rstrip("\n")
    return Parsed(body + "\n" if body else "", entries)


def uses(body: str) -> list[tuple[int, int]]:
    """`(line, number)` of each `[n]` the prose of `body` writes, in order; the line is one-based."""
    found: list[tuple[int, int]] = []
    for at, (line, code) in enumerate(fenced_lines(body)):
        if not code:
            map_prose(line, lambda prose, at=at: MARKER.sub(lambda m: found.append((at + 1, int(m.group(1)))) or m.group(0), prose))
    return found


def reference_problems(parsed: Parsed, source: str) -> list[str]:
    """What is wrong with the numbering of a page: a number with no line, a line nothing uses, a number out of order
    or defined twice, a source and place that two numbers share."""
    out: list[str] = []
    cites: dict[int, Cite] = {}
    for number, cite, line in parsed.entries:
        if number in cites:
            out.append(f"{source}:{line}: the reference [{number}] is defined twice")
        cites[number] = cite
    seen: dict[Cite, int] = {}
    for number, cite, line in parsed.entries:
        if cite in seen and seen[cite] != number:
            out.append(f"{source}:{line}: [{number}] repeats [{seen[cite]}]: one source and place has one number")
        seen.setdefault(cite, number)
    used = uses(parsed.body)
    last = 0
    for line, number in used:
        if number not in cites:
            out.append(f"{source}:{line}: [{number}] has no line `[{number}]: @key location` at the end of the page")
        elif number > last:
            if number != last + 1:
                out.append(f"{source}:{line}: [{number}] comes before [{last + 1}]: numbers run in order of first appearance")
            last = number
    for number, _, line in parsed.entries:
        if number not in {n for _, n in used}:
            out.append(f"{source}:{line}: [{number}] is defined and never used")
    return out


def to_inline(text: str) -> str:
    """A page with each `[n]` written as ` [@key, location]` and its reference lines removed: the form the model reads."""
    cites = split_references(text).cites

    def one(match: re.Match[str]) -> str:
        cite = cites.get(int(match.group(1)))
        return " " + cite.inline() if cite else match.group(0)

    body = split_references(text).body
    return "\n".join(line if code else map_prose(line, lambda prose: MARKER.sub(one, prose)) for line, code in fenced_lines(body))


def to_numbered(text: str) -> str:
    """A page with each citation `Text. [@key, location]` written as `Text.[1]`, numbered in order of first appearance,
    and its reference lines added at the end. Code is left alone."""
    numbers: dict[Cite, int] = {}

    def one(match: re.Match[str]) -> str:
        key, _, location = match.group(1).partition(",")
        return f"[{numbers.setdefault(Cite(key.strip(), location.strip()), len(numbers) + 1)}]"

    body = "\n".join(line if code else map_prose(line, lambda prose: INLINE.sub(one, prose)) for line, code in fenced_lines(text)).rstrip("\n")
    if not numbers:
        return body + "\n"
    return body + "\n\n" + "\n".join(cite.definition(number) for cite, number in numbers.items()) + "\n"


def references(parsed: Parsed, catalogue: Catalogue, source: str) -> list[Reference]:
    """The references a page numbers, in order. A key the catalogue lacks raises `CitationError` naming `source` and the line."""
    out = []
    for number, cite, line in parsed.entries:
        url = catalogue.url(cite.key, cite.location)
        if url is None:
            raise CitationError(f"{source}:{line}: the source catalogue has no key `{cite.key}`")
        out.append(Reference(number, cite.key, cite.location, url, catalogue.label(cite.key, cite.location)))
    return out


def link_references(text: str, numbers: set[int], mark: Callable[[int], str]) -> str:
    """`text` with each `[n]` of `numbers` written as `mark(n)`. Fenced code and inline code are left alone."""
    return "\n".join(
        line if code else map_prose(line, lambda prose: MARKER.sub(lambda m: mark(int(m.group(1))) if int(m.group(1)) in numbers else m.group(0), prose))
        for line, code in fenced_lines(text)
    )


def reference_item(reference: Reference, target: Callable[[int], str]) -> str:
    """One line of a page's list of references: `target(number)` is what makes the line a place `[n]` can link to."""
    url = f"<{reference.url}>" if re.search(r"[\s()]", reference.url) else reference.url
    label = re.sub(r"([\[\]<>&*_`])", r"\\\1", reference.label)
    return f"{reference.number}. {target(reference.number)}[{label}]({url})"
