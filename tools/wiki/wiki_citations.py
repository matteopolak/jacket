"""Citations of the language reference as numbered links, by the rules of crates/jaic-syntax/src/citations.rs.

A citation `[@key, location]` names a source of docs/sources/{code,videos,posts,specs}.md:

  code    https://github.com/<repo>/blob/<commit>/<path>#L<line>
  video   the video at the second the location starts (a range: its start)
  post    the post's page (also a spec's)

A paragraph's citations move to its end as `<sup>[1](url "key, location") [2](url)</sup>`.
"""

import re
from dataclasses import dataclass

from wiki_markdown import fenced_lines, map_prose

CITATION = re.compile(r"\s*\[@([^\]\s,][^\]]*)\]")
LIST_ITEM = re.compile(r"^\s*(?:[-*+]|\d+[.)])\s")
ESCAPED = " ()<>#?%[]\""


class CitationError(Exception):
    """A citation names a key the catalogue does not have."""


@dataclass(frozen=True)
class Entry:
    kind: str  # code, video or page
    url: str
    commit: str | None = None


class Catalogue:
    """The `## key` sections of the source catalogue: the first `http` line is the URL, a `Commit:` line the commit."""

    def __init__(self, code: str, videos: str, posts: str, specs: str):
        self.entries: dict[str, Entry] = {}
        for kind, text in (("code", code), ("video", videos), ("page", posts), ("page", specs)):
            self._parse(kind, text)

    def _parse(self, kind: str, text: str) -> None:
        key = url = commit = None

        def flush() -> None:
            if key is not None and url is not None:
                self.entries[key] = Entry(kind, url, commit)

        for line in text.splitlines():
            if line.startswith("## "):
                flush()
                key, url, commit = line[3:].strip(), None, None
            elif url is None and line.startswith(("https://", "http://")):
                url = line.strip()
            elif line.startswith("Commit:"):
                commit = line[len("Commit:") :].strip()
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


def split_units(lines: list[str]) -> list[tuple[int, int]]:
    """The (start, end) line ranges of a block's items: one range for a paragraph, one per item for a list."""
    starts = [number for number, line in enumerate(lines) if LIST_ITEM.match(line)]
    if not starts:
        return [(0, len(lines))]
    bounds = starts if starts[0] == 0 else [0, *starts]
    return list(zip(bounds, [*bounds[1:], len(lines)]))


def numbered(links: list[tuple[str, str]]) -> str:
    """`<sup>[1](url "title") [2](url "title")</sup>` for (url, title) pairs."""
    parts = []
    for number, (url, title) in enumerate(links, 1):
        target = f"<{url}>" if re.search(r"[\s()]", url) else url
        parts.append(f'[{number}]({target} "{title.replace(chr(34), "")}")')
    return "<sup>" + " ".join(parts) + "</sup>"


def move_citations(text: str, catalogue: Catalogue, source: str) -> str:
    """`text` with the citations of each paragraph (or list item) replaced by numbered links at its end.

    Fenced code and inline code are left alone. A citation whose key the catalogue does not have raises
    `CitationError` naming `source` and the line.
    """
    out: list[str] = []
    block: list[str] = []
    first = 0

    def flush() -> None:
        if not block:
            return
        for start, end in split_units(block):
            out.extend(convert(block[start:end], first + start))
        block.clear()

    def convert(lines: list[str], at: int) -> list[str]:
        links: list[tuple[str, str]] = []

        def take(line: str, number: int) -> str:
            def one(match: re.Match[str]) -> str:
                key, _, location = match.group(1).partition(",")
                key, location = key.strip(), location.strip()
                url = catalogue.url(key, location)
                if url is None:
                    raise CitationError(f"{source}:{number + 1}: the source catalogue has no key `{key}`")
                links.append((url, f"{key}, {location}" if location else key))
                return ""

            return map_prose(line, lambda prose: CITATION.sub(one, prose))

        done = [take(line, at + number) for number, line in enumerate(lines)]
        if not links:
            return lines
        done = [line.rstrip() for line in done]
        while done and not done[-1].strip():
            done.pop()
        done[-1] = done[-1] + " " + numbered(links)
        return done

    for number, (line, code) in enumerate(fenced_lines(text)):
        if code or not line.strip():
            flush()
            out.append(line)
            continue
        if not block:
            first = number
        block.append(line)
    flush()
    return "\n".join(out)
