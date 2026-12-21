"""Mechanical checks of a section the model wrote.

A page is the body of one section: headings, sentences that each end in one to `MAX_CITATIONS` citations, and code
blocks. `check_page` takes the model's form, `Text. [@key, h:mm:ss]`. `check_stored` takes a page of docs/spec, whose
citations are numbered (`Text.[1]` and `[1]: @key h:mm:ss` at the end), and its numbering is checked too. Both return the
problems they find; an empty list means the page may be kept.

- every paragraph or list item outside headings and code ends with a group of one to `MAX_CITATIONS` different
  `[@key, h:mm:ss]` citations, and a paragraph may carry more than one group, each after the sentences it covers;
- every citation names a claim of this section: same source key, and a time inside the claim's span (a post key
  needs no location, or the claim's line number);
- every line of a code block is a line of the `code` of a claim, and every inline code span appears in some claim;
- no run of seven words of a claim's quote is repeated;
- no version numbers, and no words that name where a rule was heard (speaker, stream, excerpt) or rank compilers.
"""
from __future__ import annotations

import re
from dataclasses import dataclass, field

from sources import media
from toolkit.specdoc.citations import reference_problems, split_references, to_inline

CITATION = re.compile(r"\[@([^\s,\]]+)(?:,\s*([^\]]*?))?\s*\]")
CITE_RUN = re.compile(r"(?:\s*\[@[^\]]*\])+")
LIST_MARKER = re.compile(r"^\s*(?:[-*]|\d+\.)\s+")
INLINE_CODE = re.compile(r"`([^`]+)`")
SENTENCE_END = re.compile(r"[.!?:]$")
SENTENCE_BOUNDARY = re.compile(r"(?<=[.!?])\s+(?=[A-Z`])")
VERSION = re.compile(r"\b\d+\.\d+\.\d+\b|\bversion\s+\d|\bv\d+\.\d+", re.I)
META = re.compile(r"\b(speaker|stream|excerpt|transcript|video|talk|claims?|according to|jonathan|blow|official)\b", re.I)
QUOTE_RUN = 7
MAX_CITATIONS = 6


def seconds(stamp: str) -> int:
    h, m, s = stamp.split(":")
    return int(h) * 3600 + int(m) * 60 + int(s)


def words(text: str) -> list[str]:
    return re.findall(r"[a-z0-9_#$@']+", text.lower())


def squash(text: str) -> str:
    return " ".join(text.split())


@dataclass
class Result:
    problems: list[str] = field(default_factory=list)
    rules: int = 0
    citations: int = 0
    cited_claims: set[str] = field(default_factory=set)


def cite_matches(key: str, locator: str, claim: dict) -> bool:
    """Whether the citation `[@key, locator]` points inside `claim`."""
    if claim["source_key"] != key:
        return False
    cite = claim["cite"]
    if "start" in cite and ":" in locator:
        return seconds(cite["start"]) <= seconds(locator) <= seconds(cite.get("end") or cite["start"])
    if locator == "":
        return True
    return str(cite.get("line")) == locator


def items(body: str) -> tuple[list[str], list[str]]:
    """(prose items, fenced code blocks) of a page body. An item is a paragraph or one list entry, in one line."""
    prose: list[str] = []
    blocks: list[str] = []
    current: list[str] | None = None
    fence: list[str] | None = None
    for line in body.splitlines():
        if line.strip().startswith("```"):
            if fence is None:
                fence = []
                current = _flush(prose, current)
            else:
                blocks.append("\n".join(fence))
                fence = None
            continue
        if fence is not None:
            fence.append(line)
            continue
        if not line.strip() or line.lstrip().startswith("#"):
            current = _flush(prose, current)
            if line.lstrip().startswith("#"):
                prose.append("\0heading " + line.strip())
            continue
        if LIST_MARKER.match(line):
            current = _flush(prose, current)
            current = [LIST_MARKER.sub("", line).strip()]
        else:
            current = (current or []) + [line.strip()]
    if fence is not None:
        blocks.append("\n".join(fence))
        prose.append("\0unclosed code block")
    _flush(prose, current)
    return prose, blocks


def _flush(prose: list[str], current: list[str] | None) -> None:
    if current:
        prose.append(" ".join(current))
    return None


def split_sentences(item: str) -> tuple[list[tuple[str, list[tuple[str, str]]]], str | None]:
    """(sentence, citations) pairs of an item, and a problem if the item does not end in a citation. Citations
    follow the sentence's end mark, as in `Text. [@a, 0:01:02]`."""
    pairs = []
    position = 0
    for run in CITE_RUN.finditer(item):
        text = item[position:run.start()].strip()
        if not text:
            return pairs, f"citations without a sentence in `{item[:60]}`"
        pairs.append((text, [(m.group(1), (m.group(2) or "").strip()) for m in CITATION.finditer(run.group())]))
        position = run.end()
    if item[position:].strip():
        return pairs, f"no citation after `{item[position:].strip()[:60]}`"
    return pairs, None


def check_page(body: str, claims: list[dict]) -> Result:
    result = Result()
    problem = result.problems.append
    prose, blocks = items(body)
    code_lines = {squash(line) for c in claims for line in (c.get("code") or "").splitlines() if line.strip()}
    known_text = squash(" ".join(f"{c['subject']} {c['claim']} {c.get('code') or ''}" for c in claims))
    section_keys = {c["source_key"] for c in claims}
    quotes = [words(c["quote"]) for c in claims if c.get("quote")]
    quote_runs = {tuple(q[i:i + QUOTE_RUN]) for q in quotes for i in range(len(q) - QUOTE_RUN + 1)}
    for item in prose:
        if item.startswith("\0heading"):
            heading = item.removeprefix("\0heading ")
            if not re.match(r"##{1,2} \S", heading):
                problem(f"headings are `##` or `###`: `{heading[:60]}`")
            elif CITATION.search(heading):
                problem(f"headings carry no citations: `{heading[:60]}`")
            continue
        if item.startswith("\0unclosed"):
            problem("a code block is not closed")
            continue
        pairs, why = split_sentences(item)
        if why:
            problem(why)
        for text, cites in pairs:
            plain = INLINE_CODE.sub("", text)
            if not SENTENCE_END.search(text):
                problem(f"a sentence must end with a full stop before its citations: `{text[-60:]}`")
            if not 1 <= len(cites) <= MAX_CITATIONS or len(set(cites)) != len(cites):
                problem(f"one to {MAX_CITATIONS} different citations after each paragraph or sentence group: `{text[:60]}`")
            result.rules += len(SENTENCE_BOUNDARY.split(plain.strip()))
            for key, locator in cites:
                result.citations += 1
                bad = media.locator_problem(key, locator) if key in section_keys else "unknown key"
                hits = [c for c in claims if cite_matches(key, locator, c)] if not bad else []
                if bad or not hits:
                    problem(f"`[@{key}, {locator}]` is not a claim of this section" + (f" ({bad})" if bad else ""))
                result.cited_claims.update(c["id"] for c in hits)
            for span in INLINE_CODE.findall(text):
                if squash(span) not in known_text:
                    problem(f"`{span}` appears in no claim")
            _forbidden(plain, quote_runs, problem)
    for block in blocks:
        for line in block.splitlines():
            if line.strip() and squash(line) not in code_lines:
                problem(f"code line is in no claim: `{line.strip()[:80]}`")
    if not result.rules:
        problem("the page has no cited sentence")
    return result


def check_stored(text: str, claims: list[dict]) -> Result:
    """`check_page` of a stored page's body (its title and scope line already removed), after the numbering of its
    references is checked: a number with no line, a line nothing uses, numbers out of order."""
    result = check_page(to_inline(text), claims)
    result.problems[:0] = reference_problems(split_references(text), "page")
    return result


def _forbidden(plain: str, quote_runs: set[tuple], problem) -> None:
    if (m := VERSION.search(plain)):
        problem(f"no version numbers: `{m.group()}`")
    if (m := META.search(plain)):
        problem(f"state the rule, not where it was said: `{m.group()}`")
    tokens = words(plain)
    for i in range(len(tokens) - QUOTE_RUN + 1):
        if tuple(tokens[i:i + QUOTE_RUN]) in quote_runs:
            problem(f"copies a source's words: `{' '.join(tokens[i:i + QUOTE_RUN])}...`")
            break


DROP_REASONS = {"vague", "conflict", "duplicate", "unsupported", "weak"}
DROPPED_MARK = "=== DROPPED ==="


def split_output(text: str) -> tuple[str, dict[str, str]]:
    """(page body, dropped claims as `{id: reason}`) of the model's answer, which is the body, then a
    `=== DROPPED ===` line, then one `<id> <reason>` line per claim left out."""
    body, _, tail = text.partition(DROPPED_MARK)
    dropped = {}
    for line in tail.splitlines():
        parts = line.split()
        if len(parts) >= 2 and parts[1].lower().strip(":,") in DROP_REASONS:
            dropped[parts[0].strip("`,")] = parts[1].lower().strip(":,")
    return body.strip() + "\n", dropped
