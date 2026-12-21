#!/usr/bin/env python3
"""Fail when CHANGELOG.md's unreleased notes are too long to read at a glance.

The notes under `## [Unreleased]` (or `## Unreleased`) become the GitHub release, so they are held to
fixed limits: notes without Highlights start with a summary, and notes with them may open with a short note
such as a greeting; either is at most SUMMARY_SENTENCES sentences and SUMMARY_WORDS words; only the SECTIONS headings in that order, at most MAX_HIGHLIGHTS highlights, and
at most BULLET_WORDS words per bullet (TABLE_CELL_WORDS per table cell). Added, Changed and Fixed may
split into `#### Name` area groups (Language and compiler, Standard library, Bindings, Tools and editors), each with an optional one-sentence summary and its list. No `<details>`
blocks: the notes are posted to Zulip, which does not render them. Link targets and a trailing
attribution such as `(#84, @someone)` are not counted, nor are images (`![...](...)` or HTML tags such as an
`<img>` table). Released sections are left alone.
`tools/bump_version.py` runs the same check before it names the section.

    python3 tools/ci/check_changelog.py
"""

import re
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.changelog import headings, release_name
from toolkit.repo import ROOT

SUMMARY_SENTENCES = 2
SUMMARY_WORDS = 30
BULLET_WORDS = 20
TABLE_CELL_WORDS = 15
MAX_HIGHLIGHTS = 12
SECTIONS = ("Highlights", "Added", "Changed", "Fixed")
GROUP_SUMMARY_SENTENCES = 1

IMAGE = re.compile(r"!\[[^\]]*\]\([^)]*\)|<[^>]*>")
LINK_TARGET = re.compile(r"\]\([^)]*\)")
ATTRIBUTION = re.compile(r"\s*\((?:#\d+|@[\w-]+)(?:,\s*(?:#\d+|@[\w-]+))*\)\s*$")
SENTENCE_END = re.compile(r"[.!?](?:\s|$)")
# A `<details>` or `<summary>` tag, which Zulip shows as text.
DETAILS = re.compile(r"</?(?:details|summary)\b")


def unreleased(text):
    """The body of the Unreleased section, or None."""
    marks = [(start, end, release_name(title)) for start, end, title in headings(text)]
    for i, (_, end, name) in enumerate(marks):
        if name == "Unreleased":
            stop = marks[i + 1][0] if i + 1 < len(marks) else len(text)
            return text[end:stop]
    return None


def words(text):
    return len(ATTRIBUTION.sub("", LINK_TARGET.sub("]", IMAGE.sub(" ", text))).split())


def preview(text):
    return " ".join(text.split()[:6]) + " ..."


def problems(text):
    """What breaks the limits in the Unreleased notes of `text` (a CHANGELOG.md)."""
    body = unreleased(text)
    if body is None:
        return []
    found = []
    parts = re.split(r"^###[ \t]+(.+?)[ \t]*$", body, flags=re.M)
    summary = parts[0].strip()
    highlights = "Highlights" in parts[1::2]
    if not highlights and not summary:
        found.append("the summary is missing: one or two sentences before the first ### heading")
    elif summary:
        sentences = len(SENTENCE_END.findall(summary))
        if sentences > SUMMARY_SENTENCES:
            found.append(f"the summary has {sentences} sentences, the limit is {SUMMARY_SENTENCES}")
        if words(summary) > SUMMARY_WORDS:
            found.append(f"the summary has {words(summary)} words, the limit is {SUMMARY_WORDS}")
    titles = parts[1::2]
    order = [SECTIONS.index(t) for t in titles if t in SECTIONS]
    for title in titles:
        if title not in SECTIONS:
            found.append(f"unknown section `### {title}`: use {', '.join(SECTIONS[:-1])} or {SECTIONS[-1]}, in that order")
    if order != sorted(set(order)):
        found.append(f"sections are out of order or repeated: use {', '.join(SECTIONS)}")
    for title, content in zip(titles, parts[2::2]):
        bullets = [line for line in content.splitlines() if re.match(r"^[-*] ", line)]
        if title == "Highlights" and len(bullets) > MAX_HIGHLIGHTS:
            found.append(f"Highlights has {len(bullets)} bullets, the limit is {MAX_HIGHLIGHTS}")
        found += section_problems(title, content)
    return found


def section_problems(title, content):
    """Bullets, tables and groups in one section. A group is a `#### Name` heading, an optional
    one-sentence summary, and its list."""
    found = []
    summary_allowed = None
    for line in content.splitlines():
        stripped = line.strip()
        if not stripped:
            continue
        group = re.match(r"^####[ \t]+(.+?)[ \t]*$", line)
        if group:
            if title == "Highlights":
                found.append("Highlights: no #### groups; keep it to one list")
            summary_allowed = group.group(1)
            continue
        if DETAILS.search(stripped):
            found.append(f"{title}: no <details> or <summary>; Zulip shows them as text, so list the changes directly")
            continue
        if re.match(r"^[-*] ", line):
            if words(line[2:]) > BULLET_WORDS:
                found.append(f"{title}: a bullet has {words(line[2:])} words, the limit is {BULLET_WORDS}: {preview(line)}")
        elif line.startswith("|"):
            for cell in stripped.strip("|").split("|"):
                if words(cell) > TABLE_CELL_WORDS:
                    found.append(f"{title}: a table cell has {words(cell)} words, the limit is {TABLE_CELL_WORDS}: {preview(cell)}")
        elif summary_allowed:
            sentences = len(SENTENCE_END.findall(stripped))
            if sentences > GROUP_SUMMARY_SENTENCES:
                found.append(f"{title}: the summary of `#### {summary_allowed}` has {sentences} sentences, the limit is {GROUP_SUMMARY_SENTENCES}")
            if words(stripped) > BULLET_WORDS:
                found.append(f"{title}: the summary of `#### {summary_allowed}` has {words(stripped)} words, the limit is {BULLET_WORDS}")
        else:
            found.append(f"{title}: write bullets or a table, not paragraphs: {preview(line)}")
        summary_allowed = None
    return found


def main():
    found = problems((ROOT / "CHANGELOG.md").read_text(encoding="utf-8"))
    for problem in found:
        print(f"CHANGELOG.md: {problem}")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
