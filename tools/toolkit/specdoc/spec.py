"""The language spec as pages: the topics of docs/language grouped, indexes of what they define, and links between topics.

`tools/spec/index.toml` names the groups, and the place that defines each keyword, directive, operator and symbol
(`page#Heading`, the heading as written, or just `page`). Everything shown comes from the pages: an entry's summary is
the first sentence of the section it points at, and a check fails when an entry points at a section that never
mentions its term, or when a page uses a keyword or directive the index does not list.
"""

import posixpath
import re
import tomllib
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

from toolkit.specdoc.citations import CITATION, Catalogue, CitationError, number_citations, reference_item
from toolkit.specdoc.markdown import CODE_SPAN, HEADING, Heading, anchor, fenced_lines, first_paragraph, first_sentence, headings, map_prose

REPO_URL = "https://github.com/matteopolak/jacket"
LANGUAGE_DIR = "docs/language"
INDEX_FILE = "tools/spec/index.toml"
TITLE = "Language specification"
LINK = re.compile(r"(?P<bang>!?)\[(?P<text>(?:[^\[\]]|\\.)*)\]\((?P<url><[^>]*>|[^)\s]*)(?P<title>\s+\"[^\"]*\")?\)")
LINK_OR_CODE = re.compile(r"(?P<link>\[(?:[^\[\]]|\\.)*\]\([^)]*\))|(?P<ticks>`+)(?P<code>.+?)(?<!`)(?P=ticks)(?!`)")
DIRECTIVE = re.compile(r"(?<![\w\"#])#[a-z_][a-z_0-9]*")
SCHEME = re.compile(r"^[a-zA-Z][a-zA-Z0-9+.-]*:")

# The generated pages: file, title, and what the page lists.
INDEXES = {
    "keywords": ("index-keywords", "Keyword index", "Every keyword of the language and the section that defines it."),
    "directives": ("index-directives", "Directive index", "Every compiler directive, written with a `#`, and the section that defines it."),
    "operators": ("index-operators", "Operator index", "Every operator and the section that defines it."),
    "symbols": ("index-symbols", "Symbol index", "Punctuation and other symbols that are not operators, and the section that defines each."),
}


LABELS = {"keywords": "Keyword", "directives": "Directive", "operators": "Operator", "symbols": "Symbol"}


@dataclass(frozen=True)
class Flavor:
    """What differs between the docs site and the wiki: how a reference number is written, and where it points."""

    name: str
    mark: Callable[[int], str]
    target: Callable[[int], str]


SITE = Flavor("site", lambda n: f"[\\[{n}\\]](#ref-{n})", lambda n: f"{{#ref-{n}}} ")
WIKI = Flavor("wiki", lambda n: f"<sup>[\\[{n}\\]](#ref-{n})</sup>", lambda n: f'<a id="ref-{n}"></a>')
FLAVORS = {"site": SITE, "wiki": WIKI}


@dataclass
class Page:
    """A topic: `stem.md` of docs/language, its title and its headings."""

    stem: str
    text: str
    title: str
    headings: list[Heading]

    @property
    def lines(self) -> list[str]:
        return self.text.split("\n")

    def intro(self) -> str:
        """The first paragraph after the title, without its citations."""
        return clean(first_paragraph(self.text))

    def section(self, heading: Heading) -> list[str]:
        """The lines under `heading`, its subsections included, up to the next heading of its level or above."""
        end = len(self.lines)
        for later in self.headings:
            if later.line > heading.line and later.level <= heading.level:
                end = later.line
                break
        return self.lines[heading.line + 1 : end]

    def own(self, heading: Heading) -> list[str]:
        """The lines under `heading` up to the next heading of any level."""
        later = [h.line for h in self.headings if h.line > heading.line]
        return self.lines[heading.line + 1 : min(later) if later else len(self.lines)]

    def find(self, name: str) -> Heading | None:
        """The first heading whose plain text, or whose anchor, is `name`."""
        return next((h for h in self.headings if name in (h.title, h.anchor)), None)


@dataclass(frozen=True)
class Target:
    """A place in a topic: its page, and the heading that starts it (the page's start when `heading` is `None`)."""

    page: Page
    heading: Heading | None

    @property
    def href(self) -> str:
        return f"{self.page.stem}.md" + (f"#{self.heading.anchor}" if self.heading else "")

    @property
    def place(self) -> str:
        return self.page.title + (f": {self.heading.title}" if self.heading else "")

    def summary(self) -> str:
        """The first sentence of the section's first paragraph, or of the page's when the section has none."""
        if self.heading is not None:
            paragraph = clean(first_paragraph("\n".join(self.page.section(self.heading))))
            if paragraph:
                return first_sentence(paragraph)
        return first_sentence(self.page.intro())


@dataclass
class Group:
    title: str
    pages: list[str]


@dataclass
class Spec:
    pages: dict[str, Page]
    groups: list[Group]
    keywords: dict[str, str]
    reserved: list[str]
    directives: dict[str, str]
    not_directives: list[str]
    operators: dict[str, dict[str, str]]
    symbols: dict[str, str]
    catalogue: Catalogue
    _targets: dict[str, Target | None] = field(default_factory=dict)

    @classmethod
    def load(cls, root: Path, language: str = LANGUAGE_DIR, index: str = INDEX_FILE) -> "Spec":
        """The spec of a checkout: the pages of `language` (not its `index.md`), `index`, and the source catalogue."""
        config = tomllib.loads((root / index).read_text(encoding="utf-8"))
        pages = {}
        for file in sorted((root / language).glob("*.md")):
            if file.name == "index.md":
                continue
            text = file.read_text(encoding="utf-8").replace("\r\n", "\n")
            found = headings(text)
            titles = [h for h in found if h.level == 1]
            pages[file.stem] = Page(file.stem, text, titles[0].title if titles else file.stem, found)
        return cls(
            pages,
            [Group(g["title"], list(g["pages"])) for g in config.get("group", [])],
            dict(config.get("keywords", {})),
            list(config.get("reserved", [])),
            dict(config.get("directives", {})),
            list(config.get("not-directives", [])),
            {group: dict(entries) for group, entries in config.get("operators", {}).items()},
            dict(config.get("symbols", {})),
            Catalogue.read(root / "docs" / "sources"),
        )

    # Targets

    def target(self, term: str, spec: str) -> Target | None:
        """Where `spec` (`page` or `page#Heading`) defines `term`; `None` when it is not a place that mentions it."""
        key = f"{term}\0{spec}"
        if key not in self._targets:
            self._targets[key] = self._resolve(term, spec)
        return self._targets[key]

    def _resolve(self, term: str, spec: str) -> Target | None:
        name, _, heading = spec.partition("#")
        page = self.pages.get(name)
        if page is None:
            return None
        if heading:
            found = page.find(heading)
            if found is None or not mentions(page.section(found), term, found.title):
                return None
            return Target(page, found)
        for found in page.headings:
            if found.level > 1 and mentions(page.own(found), term, found.title):
                return Target(page, found)
        return Target(page, None) if mentions(page.lines, term, "") else None

    def entries(self, table: dict[str, str]) -> dict[str, Target | None]:
        return {term: self.target(term, spec) for term, spec in table.items()}

    def terms(self) -> dict[str, tuple[str, Target]]:
        """The keywords and directives that a mention in a page links to: term -> (kind, definition)."""
        found: dict[str, tuple[str, Target]] = {}
        for kind, table in (("keyword", self.keywords), ("directive", self.directives)):
            for term, target in self.entries(table).items():
                if target is not None:
                    found[term] = (kind, target)
        return found

    # Checks

    def problems(self) -> list[str]:
        """What the groups, the index and the pages disagree on; empty when they agree."""
        out: list[str] = []
        listed = [stem for group in self.groups for stem in group.pages]
        for stem in sorted(set(self.pages) - set(listed)):
            out.append(f"{INDEX_FILE}: the page {stem}.md is in no group")
        for stem in sorted({s for s in listed if listed.count(s) > 1}):
            out.append(f"{INDEX_FILE}: the page {stem}.md is in more than one group")
        for stem in sorted(set(listed) - set(self.pages)):
            out.append(f"{INDEX_FILE}: a group lists {stem}.md, which is not a page of {LANGUAGE_DIR}")
        for label, table in (("keywords", self.keywords), ("directives", self.directives), ("symbols", self.symbols), *((f"operators.{g}", t) for g, t in self.operators.items())):
            for term, spec in table.items():
                if self.target(term, spec) is None:
                    out.append(f"{INDEX_FILE}: [{label}] {term} = \"{spec}\" does not point at a section of the spec that mentions {term}")
        used_keywords, used_directives = self.used()
        for word in sorted(set(used_keywords) - set(self.keywords)):
            out.append(f"{INDEX_FILE}: the keyword `{word}` is used in {', '.join(sorted(used_keywords[word]))} and has no entry in [keywords]")
        for word in sorted(set(used_directives) - set(self.directives) - set(self.not_directives)):
            out.append(f"{INDEX_FILE}: the directive `{word}` is used in {', '.join(sorted(used_directives[word]))} and has no entry in [directives]")
        for word in sorted(set(self.directives) & set(self.not_directives)):
            out.append(f"{INDEX_FILE}: {word} is both a directive and in not-directives")
        for word in sorted(set(self.keywords) - set(self.reserved)):
            out.append(f"{INDEX_FILE}: the keyword {word} is in [keywords] but not in `reserved`")
        for word in sorted(w for w in self.directives if not w.startswith("#")):
            out.append(f"{INDEX_FILE}: the directive {word} does not start with `#`")
        if out:
            return out
        try:
            files = self.render("site")
        except CitationError as error:
            return [*out, str(error)]
        return [*out, *check_links(files)]

    def used(self) -> tuple[dict[str, set[str]], dict[str, set[str]]]:
        """The reserved words that a page writes as inline code, and the directives that it writes in code: word -> pages."""
        words: dict[str, set[str]] = {}
        directives: dict[str, set[str]] = {}
        for page in self.pages.values():
            for line, code in fenced_lines(page.text):
                spans = [line] if code else [m.group(0).strip("`") for m in CODE_SPAN.finditer(line)]
                for span in spans:
                    for word in DIRECTIVE.findall(span):
                        directives.setdefault(word, set()).add(page.stem)
                    if not code and span in self.reserved:
                        words.setdefault(span, set()).add(page.stem)
        return words, directives  # type: ignore[return-value]

    # Rendering

    def render(self, flavor: str = "site") -> dict[str, str]:
        """The pages by file name: `README.md` (the contents), the four indexes, and one file per topic."""
        how = FLAVORS[flavor]
        terms = self.terms()
        files = {"README.md": self.contents()}
        files.update(self.index_pages())
        group_of = {stem: group for group in self.groups for stem in group.pages}
        order = [stem for group in self.groups for stem in group.pages]
        for stem in order:
            files[f"{stem}.md"] = self.topic(self.pages[stem], group_of[stem], terms, how)
        return files

    def topic(self, page: Page, group: Group, terms: dict[str, tuple[str, Target]], how: Flavor) -> str:
        text = self.link_terms(page, terms)
        if how.name == "site":
            # The site reads the pages from another folder, so a link out of docs/language cannot stay relative.
            text = leave_folder(text)
        text, references = number_citations(text, self.catalogue, f"{LANGUAGE_DIR}/{page.stem}.md", how.mark)
        lines = text.rstrip("\n").split("\n")
        at = after_intro(lines)
        crumbs = f"[Spec](README.md) › [{group.title}](README.md#{anchor(group.title)}) › {page.title}"
        lines[at:at] = ["", crumbs]
        lines += ["", "## See also", ""]
        lines += [f"- [{self.pages[s].title}]({s}.md)" for s in group.pages if s != page.stem]
        lines += [f"- [{title}]({stem}.md)" for stem, title, _ in INDEXES.values()]
        if references:
            lines += ["", "## References", ""]
            lines += [reference_item(r, how.target) for r in references]
        return "\n".join(lines) + "\n"

    def link_terms(self, page: Page, terms: dict[str, tuple[str, Target]]) -> str:
        """The page with the first mention of a keyword or directive in each section linked to its definition."""
        seen: set[str] = set()
        out: list[str] = []

        def one(match: re.Match[str]) -> str:
            if match.group("link"):
                return match.group(0)
            term = match.group("code")
            base = term
            if term not in terms:
                directive = re.match(r"(#[a-z_][a-z_0-9]*)[, ]", term)
                base = directive.group(1) if directive and directive.group(1) in self.directives else ""
            if not base or base not in terms or base in seen:
                return match.group(0)
            target = terms[base][1]
            if target.page.stem == page.stem:
                return match.group(0)
            seen.add(base)
            return f"[{match.group(0)}]({target.href})"

        for line, code in fenced_lines(page.text):
            if code:
                out.append(line)
            elif HEADING.match(line):
                seen.clear()
                out.append(line)
            else:
                out.append(LINK_OR_CODE.sub(one, line))
        return "\n".join(out)

    def contents(self) -> str:
        out = [
            f"# {TITLE}",
            "",
            "The rules of the language, one page per topic. Each rule ends with numbered references that open the public "
            "video, post or code it comes from.",
            "",
            "## Indexes",
            "",
        ]
        out += [f"- [{title}]({stem}.md): {summary}" for stem, title, summary in INDEXES.values()]
        for group in self.groups:
            out += ["", f"## {group.title}", ""]
            for stem in group.pages:
                page = self.pages[stem]
                out.append(f"- [{page.title}]({stem}.md): {first_sentence(page.intro())}")
        return "\n".join(out) + "\n"

    def index_pages(self) -> dict[str, str]:
        files = {}
        tables = {
            "keywords": {"": self.keywords},
            "directives": {"": self.directives},
            "operators": self.operators,
            "symbols": {"": self.symbols},
        }
        for kind, (stem, title, summary) in INDEXES.items():
            out = [f"# {title}", "", summary, "", f"[Spec](README.md) › {title}"]
            for group, table in tables[kind].items():
                out += ["", f"## {group}"] if group else []
                out += ["", f"| {LABELS[kind]} | Summary | Defined in |", "| --- | --- | --- |"]
                for term in sorted(table, key=sort_key) if kind in ("keywords", "directives") else table:
                    target = self.target(term, table[term])
                    if target is None:
                        continue
                    out.append(f"| [{code_span(term)}]({target.href}) | {cell(target.summary())} | [{cell(target.place)}]({target.href}) |")
            if kind == "operators":
                out += ["", *self.precedence()]
            files[f"{stem}.md"] = "\n".join(out) + "\n"
        return files

    def precedence(self) -> list[str]:
        """The spec's own words on precedence, linked: the first paragraph of each heading that names it."""
        out = ["## Precedence", ""]
        found = False
        for page in self.pages.values():
            for heading in page.headings:
                if re.search(r"preceden", heading.title, re.I):
                    paragraph = clean(first_paragraph("\n".join(page.section(heading))))
                    if paragraph:
                        out.append(f"- [{page.title}: {heading.title}]({page.stem}.md#{heading.anchor}): {paragraph}")
                        found = True
        return out if found else []


def sort_key(term: str) -> tuple[str, str]:
    return term.lstrip("#$").lower(), term


def code_span(text: str) -> str:
    """`text` as inline code, with a longer fence when it holds a backtick."""
    fence = "`" * (max((len(run) for run in re.findall(r"`+", text)), default=0) + 1)
    pad = " " if text.startswith("`") or text.endswith("`") else ""
    return f"{fence}{pad}{text}{pad}{fence}"


def cell(text: str) -> str:
    """`text` as the content of a table cell."""
    return text.replace("|", "\\|")


def clean(text: str) -> str:
    """`text` without its citations."""
    return " ".join(CITATION.sub("", text).split())


OPERATOR_CHARS = "+-*/%=!<>&|^~.?:@#$"


def mentions(lines: list[str], term: str, heading: str) -> bool:
    """Whether `term` is written as inline code (or in a code block, or in the heading) in `lines`.

    A word is a whole word of the code (or of the prose, for a word that is not a directive), and a symbol is not part
    of a longer run of operator characters: `+` is not found in `+=`.
    """
    start, end = term[0], term[-1]
    before = r"(?<![\w$#])" if start.isalnum() or start == "_" else "(?<![" + re.escape(OPERATOR_CHARS) + "])"
    after = r"(?!\w)" if end.isalnum() or end == "_" else "(?![" + re.escape(OPERATOR_CHARS) + "])"
    pattern = re.compile(before + re.escape(term) + after)
    word = start.isalpha() or start == "_"
    if pattern.search(heading):
        return True
    for line, code in fenced_lines("\n".join(lines)):
        if code:
            if pattern.search(line):
                return True
        elif any(pattern.search(m.group(0).strip("`")) for m in CODE_SPAN.finditer(line)):
            return True
        elif word and pattern.search(CITATION.sub("", line)):
            return True
    return False


def after_intro(lines: list[str]) -> int:
    """The index of the line after the first paragraph that follows the title."""
    at = 0
    while at < len(lines) and not lines[at].startswith("# "):
        at += 1
    at += 1
    while at < len(lines) and not lines[at].strip():
        at += 1
    while at < len(lines) and lines[at].strip():
        at += 1
    return at


def leave_folder(text: str) -> str:
    """`text` with each link that leaves docs/language pointing at its file on GitHub, so a page reads the same anywhere."""

    def one(match: re.Match[str]) -> str:
        url = match.group("url")
        raw = url[1:-1] if url.startswith("<") else url
        if not raw or raw.startswith("#") or SCHEME.match(raw):
            return match.group(0)
        path, _, fragment = raw.partition("#")
        resolved = posixpath.normpath(posixpath.join(LANGUAGE_DIR, path))
        if posixpath.dirname(resolved) == LANGUAGE_DIR:
            return match.group(0)
        suffix = f"#{fragment}" if fragment else ""
        return f"{match.group('bang')}[{match.group('text')}]({REPO_URL}/blob/main/{resolved}{suffix})"

    return "\n".join(line if code else map_prose(line, lambda prose: LINK.sub(one, prose)) for line, code in fenced_lines(text))


def check_links(files: dict[str, str]) -> list[str]:
    """The links between the pages of `files` that lead nowhere: an unknown file or an unknown anchor."""
    anchors = {name: {h.anchor for h in headings(text)} | set(re.findall(r"\{#([\w.-]+)\}", text)) | set(re.findall(r'<a id="([\w.-]+)"', text)) for name, text in files.items()}
    out = []
    for name, text in files.items():
        for line, code in fenced_lines(text):
            if code:
                continue
            for match in LINK.finditer(CODE_SPAN.sub("", line)):
                url = match.group("url").strip("<>")
                if SCHEME.match(url):
                    continue
                path, _, fragment = url.partition("#")
                target = path or name
                if target not in files:
                    out.append(f"{name}: the link {url} names a page that does not exist")
                elif fragment and fragment not in anchors[target]:
                    out.append(f"{name}: the link {url} names a heading that does not exist")
    return out
