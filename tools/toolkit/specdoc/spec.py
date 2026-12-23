"""The language spec as pages: the topics of docs/spec grouped, indexes of what they define, and links between topics.

The topics are `docs/spec/<group>/<topic>.md`. `tools/spec/index.toml` names the groups (a folder and a title each, in
order) and the place that defines each keyword, directive, operator and symbol (`page#Heading`, the heading as
written, or just `page`). Everything shown comes from the pages: the contents page, the four indexes, an entry's
summary (the first sentence that names it in the section it points at), the links from a mention to its definition, the breadcrumb
and the references. A check fails when an entry points at a section that never mentions its term, or when a page
uses a keyword or directive the index does not list.
"""

import posixpath
import re
import tomllib
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

from toolkit.specdoc.citations import MARKER, Catalogue, CitationError, Parsed, link_references, reference_item, reference_problems, references, split_references
from toolkit.specdoc.markdown import CODE_SPAN, HEADING, Heading, fenced_lines, first_paragraph, first_sentence, headings, map_prose, sentences, shorten

REPO_URL = "https://github.com/matteopolak/jacket"
SPEC_DIR = "docs/spec"
INDEX_FILE = "tools/spec/index.toml"
EXTENSIONS = "extensions"  # the group for what jaic adds to the language
TITLE = "Specification"
LINK = re.compile(r"(?P<bang>!?)\[(?P<text>(?:[^\[\]]|\\.)*)\]\((?P<url><[^>]*>|[^)\s]*)(?P<title>\s+\"[^\"]*\")?\)")
LINK_OR_CODE = re.compile(r"(?P<link>\[(?:[^\[\]]|\\.)*\]\([^)]*\))|(?P<ticks>`+)(?P<code>.+?)(?<!`)(?P=ticks)(?!`)")
DIRECTIVE = re.compile(r"(?<![\w\"#])#[a-z_][a-z_0-9]*")
SCHEME = re.compile(r"^[a-zA-Z][a-zA-Z0-9+.-]*:")

# The generated pages: file, title, and what the page lists.
INDEXES = {
    "keywords": ("index-keywords", "Keyword index", "Every keyword of the language, with `it` and `it_index`, the names a `for` loop declares, and the section that defines each."),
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
    """A topic: `<group>/<stem>.md` of docs/spec, its title, its headings and the references at its end."""

    stem: str
    group: str  # the folder of its group
    text: str  # without the reference lines
    title: str
    headings: list[Heading]
    references: Parsed

    @property
    def path(self) -> str:
        return f"{self.group}/{self.stem}.md"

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

    def href(self, folder: str = "") -> str:
        """The link to this place from a page in `folder` (the contents page and the indexes are in the root)."""
        return rel(self.page.path, folder) + (f"#{self.heading.anchor}" if self.heading else "")

    @property
    def place(self) -> str:
        return self.page.title + (f": {self.heading.title}" if self.heading else "")

    def summary(self, term: str) -> str:
        """The first sentence of the section that opens with `term`, else the first that names it; empty when none does."""
        lines = self.page.section(self.heading) if self.heading else self.page.lines
        prose = "\n".join("" if code or NOT_PROSE.match(line) else LIST_ITEM.sub("\n", line) for line, code in fenced_lines("\n".join(lines)))
        named = [s for paragraph in re.split(r"\n\s*\n", prose) for s in sentences(clean(paragraph)) if mentions([s], term, "")]
        about = (s for s in named if (first := OPENING_CODE.match(s)) and mentions([first.group(1)], term, ""))
        return shorten(next(about, named[0] if named else ""))


@dataclass
class Group:
    title: str
    folder: str
    pages: list[str]


@dataclass
class Spec:
    pages: dict[str, Page]
    groups: list[Group]
    keywords: dict[str, str]
    reserved: list[str]
    directives: dict[str, str]
    not_directives: list[str]
    not_operators: list[str]
    operators: dict[str, dict[str, str]]
    symbols: dict[str, str]
    catalogue: Catalogue
    duplicates: list[str] = field(default_factory=list)
    _targets: dict[str, Target | None] = field(default_factory=dict)

    @classmethod
    def load(cls, root: Path, spec: str = SPEC_DIR, index: str = INDEX_FILE) -> "Spec":
        """The spec of a checkout: the pages of `spec`, `index`, and the source catalogue."""
        config = tomllib.loads((root / index).read_text(encoding="utf-8"))
        pages: dict[str, Page] = {}
        duplicates = []
        for file in sorted((root / spec).glob("*/*.md")):
            if file.stem in pages:
                duplicates.append(f"{file.parent.name}/{file.name}")
                continue
            parsed = split_references(file.read_text(encoding="utf-8"))
            found = headings(parsed.body)
            titles = [h for h in found if h.level == 1]
            pages[file.stem] = Page(file.stem, file.parent.name, parsed.body, titles[0].title if titles else file.stem, found, parsed)
        return cls(
            pages,
            [Group(g["title"], g["dir"], list(g["pages"])) for g in config.get("group", [])],
            dict(config.get("keywords", {})),
            list(config.get("reserved", [])),
            dict(config.get("directives", {})),
            list(config.get("not-directives", [])),
            list(config.get("not-operators", [])),
            {group: dict(entries) for group, entries in config.get("operators", {}).items()},
            dict(config.get("symbols", {})),
            Catalogue.read(root / "docs" / "sources"),
            duplicates,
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
            out.append(f"{INDEX_FILE}: the page {self.pages[stem].path} is in no group")
        for stem in sorted({s for s in listed if listed.count(s) > 1}):
            out.append(f"{INDEX_FILE}: the page {stem}.md is in more than one group")
        for group in self.groups:
            for stem in group.pages:
                if stem not in self.pages:
                    out.append(f"{INDEX_FILE}: a group lists {stem}.md, which is not a page of {SPEC_DIR}/{group.folder}")
                elif self.pages[stem].group != group.folder:
                    out.append(f"{INDEX_FILE}: {stem}.md is listed in {group.folder} but is the file {SPEC_DIR}/{self.pages[stem].path}")
        for path in self.duplicates:
            out.append(f"{SPEC_DIR}/{path}: another page has the same name; a page name is unique across the groups")
        for page in self.pages.values():
            out += reference_problems(page.references, f"{SPEC_DIR}/{page.path}")
            if page.group != EXTENSIONS and re.search(r"\bjaic\b", "\n".join(page.lines), re.IGNORECASE):
                out.append(f"{SPEC_DIR}/{page.path}: names jaic; what jaic adds or does differently goes in {SPEC_DIR}/{EXTENSIONS}")
        for label, table in (("keywords", self.keywords), ("directives", self.directives), ("symbols", self.symbols), *((f"operators.{g}", t) for g, t in self.operators.items())):
            for term, spec in table.items():
                if self.target(term, spec) is None:
                    out.append(f"{INDEX_FILE}: [{label}] {term} = \"{spec}\" does not point at a section of the spec that mentions {term}")
        used_keywords, used_directives = self.used()
        for word in sorted(set(used_keywords) - set(self.keywords)):
            out.append(f"{INDEX_FILE}: the keyword `{word}` is used in {', '.join(sorted(used_keywords[word]))} and has no entry in [keywords]")
        for word in sorted(set(used_directives) - set(self.directives) - set(self.not_directives)):
            out.append(f"{INDEX_FILE}: the directive `{word}` is used in {', '.join(sorted(used_directives[word]))} and has no entry in [directives]")
        defined = {term for table in self.operators.values() for term in table} | set(self.symbols)
        for span, where in sorted(self.used_operators().items()):
            if span not in defined and span not in self.not_operators:
                out.append(f"{INDEX_FILE}: the operator `{span}` is used in {', '.join(sorted(where))} and has no entry in [operators] or [symbols]")
        for span in sorted(set(self.not_operators) & defined):
            out.append(f"{INDEX_FILE}: {span} is both defined and in not-operators")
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
        return words, directives

    def used_operators(self) -> dict[str, set[str]]:
        """The inline code spans of the pages that are only operator characters (`+`, `<<=`, `!!`): span -> pages."""
        spans: dict[str, set[str]] = {}
        for page in self.pages.values():
            for line, code in fenced_lines(page.text):
                if code:
                    continue
                for match in CODE_SPAN.finditer(line):
                    span = match.group(0).strip("`").strip().replace("\\|", "|")
                    if span and all(c in OPERATOR_CHARS + "[]" for c in span) and not span.startswith("#"):
                        spans.setdefault(span, set()).add(page.stem)
        return spans

    # Rendering

    def render(self, flavor: str = "site") -> dict[str, str]:
        """The pages by path: `README.md` (the contents), the four indexes, and `<group>/<topic>.md` for each topic."""
        how = FLAVORS[flavor]
        terms = self.terms()
        files = self.generated()
        group_of = {stem: group for group in self.groups for stem in group.pages}
        order = [stem for group in self.groups for stem in group.pages]
        for stem in order:
            files[self.pages[stem].path] = self.topic(self.pages[stem], group_of[stem], terms, how)
        return files

    def generated(self) -> dict[str, str]:
        """The pages made from the topics, in `docs/spec` itself: `README.md` (the contents) and the four indexes."""
        return {"README.md": self.contents(), **self.index_pages()}

    def stale(self, folder: Path) -> list[str]:
        """The generated pages of `folder` (docs/spec) that are missing or differ from `generated()`."""
        out = []
        for name, text in self.generated().items():
            file = folder / name
            if not file.is_file():
                out.append(f"{SPEC_DIR}/{name} is missing; run `python3 tools/spec/build.py --write`")
            elif file.read_text(encoding="utf-8").replace("\r\n", "\n") != text:
                out.append(f"{SPEC_DIR}/{name} is out of date; run `python3 tools/spec/build.py --write`")
        return out

    def topic(self, page: Page, group: Group, terms: dict[str, tuple[str, Target]], how: Flavor) -> str:
        found = references(page.references, self.catalogue, f"{SPEC_DIR}/{page.path}")
        text = self.link_terms(page, terms)
        if how.name == "site":
            # The site reads the pages from another folder, so a link out of docs/spec cannot stay relative.
            text = leave_folder(text, page)
        text = link_references(text, {r.number for r in found}, how.mark)
        lines = text.rstrip("\n").split("\n")
        lines += ["", "## See also", ""]
        lines += [f"- [{self.pages[s].title}]({s}.md)" for s in group.pages if s != page.stem]
        lines += [f"- [{title}](../{stem}.md)" for stem, title, _ in INDEXES.values()]
        if found:
            lines += ["", "## References", ""]
            lines += [reference_item(r, how.target) for r in found]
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
            return f"[{match.group(0)}]({target.href(page.group)})"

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
            "The rules of the language, one page per topic. Each rule ends with numbered references to the public "
            "video, post or code it comes from; the list at the end of a page names each.",
            "",
            "## Indexes",
            "",
        ]
        out += [f"- [{title}]({stem}.md): {summary}" for stem, title, summary in INDEXES.values()]
        for group in self.groups:
            out += ["", f"## {group.title}", ""]
            for stem in group.pages:
                page = self.pages[stem]
                out.append(f"- [{page.title}]({page.path}): {first_sentence(page.intro())}")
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
            out = [f"# {title}", "", summary]
            for group, table in tables[kind].items():
                out += ["", f"## {group}"] if group else []
                out += ["", f"| {LABELS[kind]} | Summary | Defined in |", "| --- | --- | --- |"]
                for term in sorted(table, key=sort_key) if kind in ("keywords", "directives") else table:
                    target = self.target(term, table[term])
                    if target is None:
                        continue
                    out.append(f"| [{cell(code_span(term))}]({target.href()}) | {cell(target.summary(term))} | [{cell(target.place)}]({target.href()}) |")
            if kind == "operators":
                out += ["", *self.precedence()]
            files[f"{stem}.md"] = "\n".join(out) + "\n"
        return files

    def precedence(self) -> list[str]:
        """The spec's own words on precedence, linked: the first paragraph of each heading that names it."""
        out = ["## Precedence", ""]
        found = False
        for page in (self.pages[stem] for group in self.groups for stem in group.pages if stem in self.pages):
            for heading in page.headings:
                if re.search(r"preceden", heading.title, re.I):
                    paragraph = clean(first_paragraph("\n".join(page.section(heading))))
                    if paragraph:
                        out.append(f"- [{page.title}: {heading.title}]({page.path}#{heading.anchor}): {paragraph}")
                        found = True
        return out if found else []


def page_folders(index: Path) -> dict[str, str]:
    """The folder of docs/spec that holds each page, by the groups of the index file `index`."""
    config = tomllib.loads(index.read_text(encoding="utf-8"))
    return {stem: group["dir"] for group in config.get("group", []) for stem in group["pages"]}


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
    """`text` without its reference numbers."""
    return " ".join(map_prose(text, lambda prose: MARKER.sub("", prose)).split())


def rel(path: str, folder: str) -> str:
    """`path` (from the root of the published pages) as a link from a page in `folder` (the root when empty)."""
    return posixpath.relpath(path, folder or ".")


# The code a sentence is about: `x` ..., The `x` ..., A `x` ...
OPENING_CODE = re.compile(r"(?:(?:The|An?) )?(`[^`]+`)")
LIST_ITEM = re.compile(r"^\s*(?:[-*]|\d+\.)\s+")
# A line of a heading, quote, table or HTML, which holds no sentence.
NOT_PROSE = re.compile(r"[#>|<]")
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
        elif word and pattern.search(line):
            return True
    return False


def leave_folder(text: str, page: Page) -> str:
    """`text` with each link that leaves the topics of docs/spec pointing at its file on GitHub, so a page reads the same anywhere."""

    def one(match: re.Match[str]) -> str:
        url = match.group("url")
        raw = url[1:-1] if url.startswith("<") else url
        if not raw or raw.startswith("#") or SCHEME.match(raw):
            return match.group(0)
        path, _, fragment = raw.partition("#")
        resolved = posixpath.normpath(posixpath.join(SPEC_DIR, page.group, path))
        if posixpath.dirname(posixpath.dirname(resolved)) == SPEC_DIR:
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
                target = posixpath.normpath(posixpath.join(posixpath.dirname(name), path)) if path else name
                if target not in files:
                    out.append(f"{name}: the link {url} names a page that does not exist")
                elif fragment and fragment not in anchors[target]:
                    out.append(f"{name}: the link {url} names a heading that does not exist")
    return out
