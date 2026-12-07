"""Markdown helpers of tools/wiki/sync.py: fences, links, sections and page names."""

import posixpath
import re
from collections.abc import Callable, Iterator

REPO_URL = "https://github.com/matteopolak/jacket"
RAW_URL = "https://raw.githubusercontent.com/matteopolak/jacket/main"

OPEN_FENCE = re.compile(r"^(\s*)(`{3,}|~{3,})(.*)$")
HEADING = re.compile(r"^(#{1,6})\s+(.*?)\s*#*\s*$")
CODE_SPAN = re.compile(r"(`+)(?:.+?)(?<!`)\1(?!`)")
LINK = re.compile(r"(?P<bang>!?)\[(?P<text>[^\]]*)\]\((?P<url><[^>]*>|[^)\s]*)(?P<title>\s+\"[^\"]*\")?\)")
SCHEME = re.compile(r"^[a-zA-Z][a-zA-Z0-9+.-]*:")
CAPTIONS = {"example": "Example", "fixed": "Fixed", "before": "Before", "after": "After"}
ANSI = re.compile(r"\x1b\[[0-9;]*m")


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


def title_of(text: str) -> str:
    """The text of the first `# ` heading, as written."""
    for line, code in fenced_lines(text):
        if not code and line.startswith("# "):
            return line[2:].strip()
    raise ValueError("no `# ` title")


def plain(heading: str) -> str:
    """A heading without its Markdown: no backticks, and a link is its text."""
    heading = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading)
    return heading.replace("`", "").strip()


def page_name(*parts: str) -> str:
    """A wiki page name from title words: a file name GitHub shows as the words with spaces, no punctuation but `_ . +`."""
    words: list[str] = []
    for part in parts:
        part = plain(part).replace("/", " ")
        part = re.sub(r"[^\w .+-]", "", part)
        words.extend(part.split())
    return re.sub(r"-{2,}", "-", "-".join(words)).strip("-")


def drop_title(text: str) -> str:
    """`text` without its first `# ` heading and the blank line after it."""
    lines = text.split("\n")
    for number, (line, code) in enumerate(fenced_lines(text)):
        if not code and line.startswith("# "):
            rest = lines[number + 1 :]
            while rest and not rest[0].strip():
                rest.pop(0)
            return "\n".join(lines[:number] + rest)
    return text


def drop_sections(text: str, headings: set[str]) -> str:
    """`text` without the sections whose heading text is in `headings`: from the heading to the next one of the same or a higher level."""
    out: list[str] = []
    skipping = 0
    for line, code in fenced_lines(text):
        match = None if code else HEADING.match(line)
        if match:
            level = len(match.group(1))
            if skipping and level <= skipping:
                skipping = 0
            if not skipping and plain(match.group(2)) in headings:
                skipping = level
        if not skipping:
            out.append(line)
    return "\n".join(out)


def anchor(heading: str) -> str:
    """The `#fragment` GitHub gives a heading: lower case, punctuation dropped, spaces as dashes."""
    return re.sub(r"[^\w\- ]", "", heading.strip().lower()).replace(" ", "-")


def split_sections(text: str) -> tuple[str, list[tuple[str, str]]]:
    """The text before the first `## ` heading, and each `## ` section after it as (heading, body without it)."""
    head: list[str] = []
    sections: list[tuple[str, list[str]]] = []
    for line, code in fenced_lines(text):
        if not code and line.startswith("## "):
            sections.append((line[3:].strip(), []))
            continue
        (sections[-1][1] if sections else head).append(line)
    return "\n".join(head), [(title, "\n".join(body)) for title, body in sections]


def demote_headings(text: str, by: int) -> str:
    """Every heading of `text` moved `by` levels down (up when negative), staying between `#` and `######`."""
    out = []
    for line, code in fenced_lines(text):
        match = None if code else HEADING.match(line)
        if match:
            line = "#" * max(1, min(6, len(match.group(1)) + by)) + " " + match.group(2)
        out.append(line)
    return "\n".join(out)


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


def first_sentence(paragraph: str, limit: int = 200) -> str:
    """The first sentence of `paragraph`, cut at a word (with `...`) when it is longer than `limit`."""
    paragraph = " ".join(paragraph.split())
    match = re.search(r"(?<![A-Za-z]\.[a-z])(?<!e\.g)(?<!i\.e)(?<!vs)[.!?](?=\s+[A-Z`\[(]|$)", paragraph)
    sentence = paragraph[: match.end()] if match else paragraph
    if len(sentence) > limit:
        sentence = sentence[:limit].rsplit(" ", 1)[0].rstrip(",;:") + "..."
    return sentence


def retarget(
    target: str,
    source: str,
    pages: dict[str, str],
    is_dir: Callable[[str], bool],
    image: bool = False,
) -> str:
    """Where a link in the repository file `source` leads on the wiki.

    A link to a doc that is a wiki page goes to the page (the `#fragment` kept), or to the page a `doc.md#fragment`
    entry names; any other repository file goes to
    GitHub (a folder to its tree), an image to its raw file. Web links and `#fragments` stay as they are.
    """
    if target.startswith("<") and target.endswith(">"):
        target = target[1:-1]
    if not target or target.startswith("#") or SCHEME.match(target):
        return target
    path, _, fragment = target.partition("#")
    resolved = posixpath.normpath(posixpath.join(posixpath.dirname(source), path))
    if resolved.startswith(".."):
        raise ValueError(f"{source}: the link {target} leaves the repository")
    suffix = "#" + fragment if fragment else ""
    if fragment and f"{resolved}#{fragment}" in pages:
        # A heading that moved to a page of its own (a split guide); the entry names the page and its fragment.
        return pages[f"{resolved}#{fragment}"]
    if resolved in pages:
        return pages[resolved] + suffix
    if image:
        return f"{RAW_URL}/{resolved}"
    kind = "tree" if path.endswith("/") or is_dir(resolved) else "blob"
    return f"{REPO_URL}/{kind}/main/{resolved}{suffix}"


def rewrite_links(
    text: str,
    source: str,
    pages: dict[str, str],
    is_dir: Callable[[str], bool],
    other: Callable[[str], str | None] = lambda target: None,
) -> str:
    """`text` with every link outside code pointing at its wiki place (see `retarget`).

    `other(target)` may answer first for a target of its own kind (the `jaidoc:` links of a doc comment): its answer
    replaces the target; an answer of `""` leaves the link text alone, and `"`"` makes it a code span.
    """

    def change(line: str) -> str:
        def one(match: re.Match[str]) -> str:
            raw = match.group("url")
            answer = other(raw[1:-1] if raw.startswith("<") else raw)
            if answer is not None:
                if answer in ("", "`"):
                    return answer + match.group("text") + answer
                target = answer
            else:
                target = retarget(raw, source, pages, is_dir, bool(match.group("bang")))
            if re.search(r"[\s()]", target):
                target = f"<{target}>"
            return f"{match.group('bang')}[{match.group('text')}]({target}{match.group('title') or ''})"

        return LINK.sub(one, line)

    out = []
    for line, code in fenced_lines(text):
        out.append(line if code else map_prose(line, change))
    return "\n".join(out)


def strip_ansi(text: str) -> str:
    return ANSI.sub("", text)


def console_text(runs: list[dict[str, str]]) -> str:
    """The text of a `console` fence from its recorded runs: each command after `$ `, then what it printed."""
    parts = []
    for run in runs:
        parts.append("$ " + run["command"])
        output = strip_ansi(run["output"])
        if output:
            parts.append(output)
    return "\n".join(parts)


def normalize_fences(text: str, source: str, recorded: list[list[dict[str, str]]] | None = None) -> str:
    """`text` with the docs site's code block words turned into what GitHub shows.

    `jai example`, `jai fixed` (and `before`, `after`) become plain `jai` blocks under a short caption, `diagnostic`
    becomes `text`, `jai program=...`, `fragment`, `compile_fail` and the like become `jai`, and a `console` block
    shows its recorded run (`recorded`, from `<page>.console.json`) after it is checked against the page's text.
    """
    out: list[str] = []
    lines = text.split("\n")
    number = 0
    consoles = 0
    while number < len(lines):
        line = lines[number]
        opened = OPEN_FENCE.match(line)
        if not opened:
            out.append(line)
            number += 1
            continue
        indent, fence, info = opened.groups()
        words = info.split()
        lang = words[0] if words else ""
        caption = None
        if lang == "jai":
            caption = next((CAPTIONS[w] for w in words[1:] if w in CAPTIONS), None)
        elif lang == "diagnostic":
            caption, lang = "Diagnostic", "text"
        end = number + 1
        while end < len(lines) and not (lines[end].strip().startswith(fence[0] * len(fence)) and not lines[end].strip().strip(fence[0])):
            end += 1
        body = lines[number + 1 : end]
        if lang == "console" and recorded is not None:
            if consoles >= len(recorded):
                raise ValueError(f"{source}: more console blocks than recorded runs; run `jacket doc --accept`")
            shown = console_text(recorded[consoles])
            if shown.split("\n") != body:
                raise ValueError(f"{source}: console block {consoles + 1} differs from its recorded run; run `jacket doc --accept`")
            consoles += 1
        if caption:
            if out and out[-1].strip():
                out.append("")
            out.extend([f"{indent}*{caption}*", ""])
        out.append(f"{indent}{fence}{lang}")
        out.extend(body)
        if end < len(lines):
            out.append(lines[end])
        number = end + 1
    if recorded is not None and consoles != len(recorded):
        raise ValueError(f"{source}: {len(recorded)} recorded console runs, {consoles} console blocks; run `jacket doc --accept`")
    return "\n".join(out)
