"""Citations of the language spec as numbered references, by the rules of crates/jaic-syntax/src/citations.rs.

A citation `[@key, location]` names a source of docs/sources/{code,videos,posts,specs}.md:

  code    https://github.com/<repo>/blob/<commit>/<path>#L<line>
  video   the video at the second the location starts (a range: its start)
  post    the post's page (also a spec's)

`number_citations` replaces the citations of a page with numbers, in order of first appearance, and gives the
references they number: `[1]` in the text, and a list at the end of the page that links each to its source.
"""

import re
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

from toolkit.specdoc.markdown import fenced_lines, map_prose

CITATION = re.compile(r"\s*\[@([^\]\s,][^\]]*)\]")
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


def number_citations(text: str, catalogue: Catalogue, source: str, mark: Callable[[int], str]) -> tuple[str, list[Reference]]:
    """`text` with each citation replaced by `mark(number)`, and the references numbered.

    The same source and place get one number on a page. Fenced code and inline code are left alone. A citation whose
    key the catalogue does not have raises `CitationError` naming `source` and the line.
    """
    references: list[Reference] = []
    numbers: dict[tuple[str, str], int] = {}

    def one(match: re.Match[str], line: int) -> str:
        key, _, location = match.group(1).partition(",")
        key, location = key.strip(), location.strip()
        url = catalogue.url(key, location)
        if url is None:
            raise CitationError(f"{source}:{line + 1}: the source catalogue has no key `{key}`")
        number = numbers.get((key, location))
        if number is None:
            number = numbers[(key, location)] = len(references) + 1
            references.append(Reference(number, key, location, url, catalogue.label(key, location)))
        return mark(number)

    out = []
    for line, (text_line, code) in enumerate(fenced_lines(text)):
        if code:
            out.append(text_line)
        else:
            out.append(map_prose(text_line, lambda prose, n=line: CITATION.sub(lambda m: one(m, n), prose)))
    return "\n".join(out), references


def reference_item(reference: Reference, target: Callable[[int], str]) -> str:
    """One line of a page's list of references: `target(number)` is what makes the line a place `[n]` can link to."""
    url = f"<{reference.url}>" if re.search(r"[\s()]", reference.url) else reference.url
    label = re.sub(r"([\[\]<>&*_`])", r"\\\1", reference.label)
    return f"{reference.number}. {target(reference.number)}[{label}]({url})"
