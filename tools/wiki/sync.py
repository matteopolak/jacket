#!/usr/bin/env python3
"""Turn the repository's docs into the pages of the GitHub wiki, mechanically.

Four sections: Learn (docs/book), the specification (docs/spec, with contents, indexes and numbered references), the tools
(the user guides in TOOL_GROUPS) and the standard library (one page per module, from `jaic -doc_model`). Nobody
edits a wiki page: fix the doc it comes from.

    python3 tools/wiki/sync.py --jaic target/release/jaic --out DIR   # write the pages into DIR
    python3 tools/wiki/sync.py --jaic target/release/jaic --push      # clone the wiki, sync, push

`--out` removes the pages the docs no longer make, except the ones another script owns (FOREIGN_PAGES). `--push`
needs `GH_TOKEN` or `GITHUB_TOKEN` and a wiki that exists: GitHub makes `matteopolak/jacket.wiki.git` when the
first page is saved in the web UI. `--also COMMAND` runs a command after the pages are written and before they are
committed, with `{wiki}` replaced by the folder: that is where `tools/ci/scheduled_report.py --out {wiki}` plugs in.

The [wiki](https://github.com/matteopolak/jacket/wiki) is the docs as pages GitHub renders. This script writes every page from the repository; nobody edits a wiki page. A page that reads badly is fixed in the doc it comes from.

## What goes where

| Wiki section | Source | Pages |
|---|---|---|
| Learn | `docs/book/`, in the order of `docs/book/README.md` | `Learn`, `<chapter>` |
| Specification | `docs/spec/`, grouped by `tools/spec/index.toml` (see `tools/spec/build.py`) | `Specification`, `<topic>`, `Keyword-index`, `Directive-index`, `Operator-index`, `Symbol-index` |
| Tools | the user guides listed in `TOOL_GROUPS` in `sync.py`, plus the command-line and lint rule references | `Tools`, `<guide>`, `<category>-lint-rules` |
| Standard library | one page per module `jacket doc` documents | `Standard-library`, `<module>-module` |

`Home` is made of the intros of those docs, and `_Sidebar` lists the sections with the groups of each one's contents page. The standard library is grouped as on the docs site.

- Page names are the title with spaces as hyphens (`Arrays-and-slices`, `Extensions-Json-module`), because GitHub shows the name as the title of the page. `#run` becomes `run-directive`. Two pages with the same name stop the sync; give one of them another title or label. A link between docs becomes a link between pages, with its `#fragment`. A link to a repository file that is not a page goes to GitHub, and an image to its raw file.
- A chapter of the book links to its page on the docs site, where its programs run. Code blocks are plain `jai` blocks. A `console` block shows the output recorded in `<chapter>.console.json`, without colours.
- The spec pages are the ones the docs site shows (`tools/toolkit/specdoc`, see `tools/spec/build.py`): the contents page lists the topics by part, the four indexes list keywords, directives, operators and symbols, and each topic has a breadcrumb, links to the definitions of the keywords and directives it mentions, and "See also". A citation is a raised `[1]` after its sentence, numbered over the page, and the references at the page's end link the video at the second, the code at the line of the catalogued commit, or the post. A key the catalogue lacks stops the sync with the file and line, and so does a page, keyword or directive that `tools/spec/index.toml` does not cover.
- A module page has its doc comment, its `#import` line, its parameters, and a table of its public declarations with a one-line summary, under a link to the module's page on the docs site. Declarations with no description are counted, not listed.
- Sections of a doc named `Changing it` are for maintainers and stay out. Which tool docs are on the wiki is the `TOOL_GROUPS` list. A guide marked `split=True` there (the lint rules) gets one page per `## ` section, and links to its headings go to the page that holds them.

## Running it

The module pages come from `jaic -doc_model`, so the sync needs a `jaic`. It needs no LLVM:

```sh
cargo build --release --no-default-features -p jaic-cli
python3 tools/wiki/sync.py --jaic target/release/jaic --out /tmp/wiki-pages
```
`--out DIR` writes the whole page set into `DIR` and removes the `.md` pages the docs no longer make. Same docs, same bytes. It never touches the pages other scripts own (`FOREIGN_PAGES`): `Scheduled-checks.md` (`tools/ci/scheduled_report.py`) and `Benchmarks.md` with the `benchmarks/` folder (`tools/bench/wiki.py`).

`--push` clones the wiki into a temporary folder, syncs into it, and pushes a `Sync from <commit>` commit when something changed. It reads the token from `GH_TOKEN` or `GITHUB_TOKEN` and gives it to git through its environment. GitHub creates the wiki repository when the first page is saved in the web UI; before that the clone fails, and the message says so. `--also COMMAND` runs a command on the folder (`{wiki}`) before the commit.

The `wiki` workflow runs `--push` on every push to `main` that changes `docs/`, `stdlib/`, `tools/wiki/`, `tools/spec/` or `tools/toolkit/specdoc/`. Tests: `python3 tools/discover_tests.py -s tools/wiki`.
"""

import argparse
import base64
import json
import os
import posixpath
import re
import shlex
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.cli import add_jaic_argument
import tomllib
from toolkit.repo import ROOT
from toolkit.specdoc.spec import SPEC_DIR, Spec
from wiki_markdown import (
    REPO_URL,
    anchor,
    demote_headings,
    drop_sections,
    drop_title,
    fenced_lines,
    first_paragraph,
    first_sentence,
    map_prose,
    normalize_fences,
    page_name,
    plain,
    rewrite_links,
    split_sections,
    title_of,
)
from wiki_stdlib import Module, module_page, module_summary, modules, read_models

WIKI_CLONE_URL = "https://github.com/matteopolak/jacket.wiki.git"
SITE = "https://jacket.matteopolak.com"
# Pages another script writes into the wiki; a sync never writes, changes or removes them. Only top-level `.md`
# files are ever removed, so the `benchmarks/` folder that tools/bench/wiki.py fills is left alone too.
FOREIGN_PAGES = {"Scheduled-checks.md", "Benchmarks.md"}
# Those pages as (label, page) for the sidebar and Home, which link them.
FOREIGN_LINKS = [("Benchmarks", "Benchmarks"), ("Scheduled checks", "Scheduled-checks")]
# Sections of a doc that are for people changing the tool, not using it.
MAINTAINER_SECTIONS = {"Changing it"}


@dataclass(frozen=True)
class Guide:
    """One tools page: a doc, the name it goes by, and sections of it that stay out."""

    path: str
    label: str
    drop: frozenset[str] = frozenset()
    # One page for the text before the first `## ` heading, and one under it for each `## ` section.
    split: bool = False


def guide(path: str, label: str, *drop: str, split: bool = False) -> Guide:
    return Guide(path, label, frozenset(drop), split)


# The user-facing tool docs, in sidebar order. The developer and CI docs of docs/README.md ("Compiler", "Native and
# browser", "Building and testing") and the stdlib internals stay out.
TOOL_GROUPS: list[tuple[str, list[Guide]]] = [
    (
        "The toolchain",
        [
            guide("docs/features.md", "Features"),
            guide("docs/tools/install.md", "Install"),
            guide("docs/tools/prerequisites.md", "Prerequisites"),
            guide("docs/tools/jacket.md", "jacket"),
            guide("docs/tools/cli.md", "jaic command line"),
            guide("docs/tools/diagnostics.md", "Diagnostics"),
            guide("docs/tools/debugging-programs.md", "Debugging a program"),
            guide("docs/tools/debugging-compile-time-code.md", "Debugging compile-time code"),
            guide("docs/tools/jacket-test.md", "jacket test"),
            guide("docs/tools/jacket-bench.md", "jacket bench"),
            guide("docs/tools/jacket-doc.md", "jacket doc"),
            guide("docs/tools/jacket-migrate.md", "jacket migrate"),
            guide("docs/tools/dependencies.md", "jacket dep"),
            guide("docs/tools/workspaces.md", "Project workspaces"),
            guide("docs/tools/c-libraries.md", "C and C++ libraries"),
            guide("docs/tools/build-profiles.md", "Build profile settings"),
            guide("docs/extensions/build-profile.md", "Build profiles in a metaprogram"),
            guide("docs/tools/output-folder.md", "Output folder"),
            guide("docs/tools/update-notice.md", "Update notice"),
            guide("docs/tools/playground.md", "Playground"),
        ],
    ),
    (
        "Targets",
        [
            guide("docs/targets/README.md", "Targets"),
            guide("docs/targets/windows.md", "Windows"),
            guide("docs/targets/android.md", "Android"),
            guide("docs/targets/ios.md", "iOS"),
            guide("docs/targets/steam-deck.md", "Steam Deck"),
            guide("docs/targets/wasm-target.md", "WebAssembly"),
            guide("docs/targets/embedded.md", "Embedded"),
            guide("docs/targets/toolchain-discovery.md", "Toolchain discovery"),
            guide("docs/targets/sanitizers.md", "Sanitizers"),
            guide("docs/targets/debug-info.md", "Debug information"),
            guide("docs/targets/debugger-visualizers.md", "Debugger visualizers"),
        ],
    ),
    (
        "Formatting and linting",
        [
            guide("docs/tools/jaifmt.md", "jaifmt"),
            guide("docs/tools/jaifmt-rules.md", "Format rules"),
            guide("docs/tools/jailint.md", "jailint"),
            guide("docs/reference/lint-rules.md", "Lint rules", split=True),
        ],
    ),
    (
        "Editors",
        [
            guide("docs/editors/language-server.md", "Language server"),
            guide("docs/editors/vscode-extension.md", "VS Code"),
            guide("docs/editors/neovim-plugin.md", "Neovim"),
            guide("docs/editors/emacs.md", "Emacs"),
            guide("docs/editors/zed-extension.md", "Zed"),
            guide("docs/editors/workspace-trust.md", "Workspace trust"),
            guide("docs/editors/jacket-toml-in-the-editor.md", "jacket.toml in the editor"),
        ],
    ),
    (
        "Reference",
        [
            guide("docs/reference/tools.md", "Command-line reference"),
            guide("docs/tools/environment.md", "Environment variables"),
            guide("docs/tools/community-chat.md", "Community chat"),
        ],
    ),
]

BOOK_FILE = "docs/book/README.md"
BOOK_LINK = re.compile(r"^\s*\d+\.\s+\[(?P<title>[^\]]+)\]\((?P<path>[^)#]+\.md)\)")
SPEC = "Specification"
SPEC_INDEXES = "Indexes"


@dataclass
class Page:
    name: str
    section: str  # Home, Learn, Specification, Tools, Standard library
    label: str  # the sidebar text
    text: str
    group: str = ""  # a sub-heading of the section in the sidebar and its index page
    parent: str = ""  # the page this one is a section of (a split guide); left out of the sidebar


@dataclass
class Site:
    pages: dict[str, Page] = field(default_factory=dict)
    models: dict[str, dict] = field(default_factory=dict)
    module_list: list[Module] = field(default_factory=list)

    def add(self, page: Page) -> None:
        clash = next((n for n in self.pages if n.lower() == page.name.lower()), None)
        if clash:
            raise SystemExit(f"two wiki pages are named {page.name} and {clash}")
        self.pages[page.name] = page

    def section(self, name: str) -> list[Page]:
        return [page for page in self.pages.values() if page.section == name]

    def files(self) -> dict[str, str]:
        """The files of the wiki, by name without `.md`."""
        return {name: page.text for name, page in sorted(self.pages.items())}


class Docs:
    """The docs of one checkout, read and rewritten for the wiki."""

    def __init__(self, root: Path):
        self.root = root
        self.toml = tomllib.loads((root / "jacket.toml").read_text(encoding="utf-8"))
        self.doc = self.toml["doc"]
        self.names: dict[str, str] = {}  # repository path -> wiki page name

    def read(self, path: str) -> str:
        return (self.root / path).read_text(encoding="utf-8").replace("\r\n", "\n")

    def is_dir(self, path: str) -> bool:
        return (self.root / path).is_dir()

    def recorded(self, path: str) -> list | None:
        """The recorded console runs beside a doc (`<doc>.console.json`), when it has any."""
        file = self.root / (path.removesuffix(".md") + ".console.json")
        if not file.is_file():
            return None
        return json.loads(file.read_text(encoding="utf-8"))["blocks"]

    def render(
        self,
        path: str,
        label: str,
        *,
        drop: frozenset[str] = frozenset(),
        banner: str = "",
        edit=lambda text: text,
    ) -> str:
        """A doc as a wiki page body: its maintainer sections dropped, code blocks and links made for GitHub."""
        text = drop_sections(self.read(path), MAINTAINER_SECTIONS | drop)
        text = edit(text)
        text = normalize_fences(text, path, self.recorded(path))
        text = rewrite_links(text, path, self.names, self.is_dir)
        leftover = [line for line, code in fenced_lines(text) if not code and re.search(r"\[@[\w/.-]+[,\]]", map_prose(line, lambda p: p))]
        if leftover:
            raise SystemExit(f"{path}: a citation is left in the page: {leftover[0][:100]}")
        if page_name(title_of(text)) == page_name(label):
            text = drop_title(text)
        foot = f"\n\n---\n\nGenerated from [`{path}`]({REPO_URL}/blob/main/{path})."
        text = text.strip("\n")
        if banner:
            top, _, rest = text.partition("\n") if text.startswith("# ") else ("", "", text)
            text = (top + "\n\n" if top else "") + banner + "\n\n" + rest.lstrip("\n")
        return text + foot + "\n"


def book_chapters(docs: Docs) -> list[tuple[str, str]]:
    """(path, title) of the chapters `docs/book/README.md` lists, in order."""
    found = []
    for line in docs.read(BOOK_FILE).split("\n"):
        match = BOOK_LINK.match(line)
        if match:
            found.append((posixpath.join("docs/book", match.group("path")), match.group("title")))
    return found


def jaidoc_links(found: list[Module]):
    """A resolver for the `jaidoc:Module/item` links of doc comments, for a page of `current`.

    A link into another module goes to that module's wiki page, one into the page's own module is the name as
    code, and one that names no module is the plain text.
    """
    by_id = {module.id: module.page for module in found}

    def resolve(text: str, current: str) -> str:
        def other(target: str) -> str | None:
            if not target.startswith("jaidoc:"):
                return target
            parts = target[len("jaidoc:") :].split("#")[0].split("/")
            for end in range(len(parts), 0, -1):
                module = "/".join(parts[:end])
                if module in by_id:
                    return "`" if module == current else by_id[module]
            return ""

        return rewrite_links(text, "", {}, lambda path: False, other)

    return resolve


def build(root: Path, models: dict[str, dict] | None = None, jaic: Path | None = None, tools=TOOL_GROUPS) -> Site:
    """Every page of the wiki. `models` are the `jaic -doc_model` answers by module id; without them `jaic` is run."""
    docs = Docs(root)
    site = Site()
    chapters = book_chapters(docs)
    spec = Spec.load(root)
    problems = spec.problems()
    if problems:
        raise SystemExit("the spec pages are inconsistent:\n" + "\n".join(problems))
    found = modules(root, docs.doc)
    if models is None:
        models = read_models(jaic or Path("jaic"), root, found)
    site.models, site.module_list = models, found

    docs.names[BOOK_FILE] = "Learn"
    for path, _ in chapters:
        docs.names[path] = page_name(title_of(docs.read(path)))
    spec_files = spec.render("wiki")
    for name, text in spec_files.items():
        docs.names[f"{SPEC_DIR}/{name}"] = SPEC if name == "README.md" else page_name(title_of(text))
    for _, guides in tools:
        for item in guides:
            docs.names[item.path] = page_name(item.label)
            if item.split:
                name_sections(docs, item)

    book_name = str(docs.toml["doc"].get("book", {}).get("name", "Learn")).lower()
    learn_url = f"{SITE}/{book_name}"

    site.add(Page("Learn", "Learn", "Contents", docs.render(BOOK_FILE, "Contents", banner=f"> Run the programs on [the docs site]({learn_url}).")))
    for path, title in chapters:
        stem = posixpath.basename(path).removesuffix(".md")
        banner = f"> Edit and run the programs of this chapter on [the docs site]({learn_url}/{stem})."
        site.add(Page(docs.names[path], "Learn", plain(title), docs.render(path, plain(title_of(docs.read(path))), banner=banner)))

    add_spec(site, docs, spec, spec_files)

    for group, guides in tools:
        for item in guides:
            if item.split:
                add_split_guide(site, docs, item, group)
            else:
                site.add(Page(docs.names[item.path], "Tools", item.label, docs.render(item.path, item.label, drop=item.drop), group))
    site.add(Page("Tools", "Tools", "Overview", tools_index(site, tools, docs)))

    resolve = jaidoc_links(found)
    for module in found:
        text = module_page(module, models[module.id], SITE, lambda t, m=module.id: resolve(t, m))
        site.add(Page(module.page, "Standard library", module.id, text + footer(f"stdlib/{module.id}/module.jai"), module.group))
    site.add(Page("Standard-library", "Standard library", "Overview", stdlib_index(site, docs, resolve)))

    site.add(Page("Home", "Home", "Home", home(docs, site)))
    site.add(Page("_Sidebar", "", "", sidebar(site)))
    return site


def add_spec(site: Site, docs: Docs, spec: Spec, files: dict[str, str]) -> None:
    """The Specification section: its contents page, its indexes and its topics, each under its group of the contents page, each with a breadcrumb line."""
    group_of = {spec.pages[stem].path: group.title for group in spec.groups for stem in group.pages}
    for name, text in files.items():
        path = f"{SPEC_DIR}/{name}"
        label = "Contents" if name == "README.md" else plain(title_of(text))
        text = rewrite_links(normalize_fences(text, path), path, docs.names, docs.is_dir)
        if name == "README.md":
            note = f"Generated from [`{SPEC_DIR}/`]({REPO_URL}/tree/main/{SPEC_DIR}) and `tools/spec/index.toml`."
        elif name in group_of:
            note = f"Source: [`{path}`]({REPO_URL}/blob/main/{path}), published with its references linked."
        else:
            note = f"Generated from the pages of [`{SPEC_DIR}/`]({REPO_URL}/tree/main/{SPEC_DIR}) and `tools/spec/index.toml`."
        text = drop_title(text).strip("\n") + f"\n\n---\n\n{note}\n"
        if name != "README.md":
            text = f"{spec_crumbs(label, group_of.get(name))}\n\n{text}"
        site.add(Page(docs.names[path], SPEC, label, text, group_of.get(name, "" if name == "README.md" else SPEC_INDEXES)))


def spec_crumbs(label: str, group: str | None) -> str:
    """The line above a Specification page: `Specification › Group › Page`, the root and the group linking to the contents page."""
    trail = [f"[{SPEC}]({SPEC})"]
    if group:
        trail.append(f"[{group}]({SPEC}#{anchor(group)})")
    return " \u203a ".join([*trail, label])


def section_pages(docs: Docs, item: Guide) -> tuple[str, list[tuple[str, str, str]]]:
    """A split guide's opening text and its sections as (page name, heading, body)."""
    head, sections = split_sections(drop_sections(docs.read(item.path), MAINTAINER_SECTIONS | item.drop))
    return head, [(page_name(f"{plain(title)} {item.label.lower()}"), title, body) for title, body in sections]


def name_sections(docs: Docs, item: Guide) -> None:
    """Map each heading of a split guide's sections to its page, so `guide.md#heading` links find it."""
    for name, title, body in section_pages(docs, item)[1]:
        docs.names[f"{item.path}#{anchor(plain(title))}"] = name
        for line, code in fenced_lines(body):
            if not code and line.startswith("#"):
                fragment = anchor(plain(line.lstrip("#")))
                docs.names[f"{item.path}#{fragment}"] = f"{name}#{fragment}"


def add_split_guide(site: Site, docs: Docs, item: Guide, group: str) -> None:
    """A long guide as one page for its opening and one under it for each `## ` section."""
    file = posixpath.basename(item.path)

    def local(text: str) -> str:
        # In-page links name the file, so they reach the section page that holds their heading.
        return "\n".join(line if code else line.replace("](#", f"]({file}#") for line, code in fenced_lines(text))

    head, sections = section_pages(docs, item)
    site.add(Page(docs.names[item.path], "Tools", item.label, docs.render(item.path, item.label, drop=item.drop, edit=lambda _: local(head)), group))
    for name, title, body in sections:
        text = f"# {title}\n\n" + demote_headings(body.strip("\n"), -1)
        site.add(Page(name, "Tools", plain(title), docs.render(item.path, plain(title), edit=lambda _, t=text: local(t)), group, docs.names[item.path]))


def footer(path: str) -> str:
    return f"\n---\n\nGenerated from [`{path}`]({REPO_URL}/blob/main/{path}) and its doc comments.\n"


def intro(docs: Docs, path: str) -> str:
    """The first paragraph of a doc, with its links made for the wiki."""
    paragraph = first_paragraph(docs.read(path))
    return rewrite_links(paragraph, path, docs.names, docs.is_dir)


def tools_index(site: Site, tools, docs: Docs) -> str:
    out = ["# Tools", "", intro(docs, "docs/reference/tools.md"), ""]
    for group, guides in tools:
        out += [f"## {group}", ""]
        for item in guides:
            sentence = first_sentence(rewrite_links(first_paragraph(docs.read(item.path)), item.path, docs.names, docs.is_dir))
            out.append(f"- [{item.label}]({docs.names[item.path]}): {sentence}")
        out.append("")
    return "\n".join(out).rstrip("\n") + "\n"


def stdlib_index(site: Site, docs: Docs, resolve) -> str:
    out = [
        "# Standard library",
        "",
        f"{docs.doc.get('description', '').rstrip('.')}. Every module has a page here with its summary and its public declarations; "
        f"the [docs site]({SITE}) has the full reference with signatures and examples.",
        "",
    ]
    # The first category is the library itself, which the page's title names. Every other one is a section of its groups.
    groups = stdlib_groups(site)
    library = current = groups[0][0] if groups else ""
    for category, group, members in groups:
        if category != current:
            out += [f"## {category}", ""]
            current = category
        out += [f"{'##' if category == library else '###'} {group}", ""]
        for module in members:
            summary = resolve(module_summary(site.models[module.id]), "")
            out.append(f"- [{module.id}]({module.page})" + (f": {summary}" if summary else ""))
        out.append("")
    return "\n".join(out).rstrip("\n") + "\n"


def stdlib_groups(site: Site) -> list[tuple[str, str, list[Module]]]:
    """(category, group, modules) in the docs site's order: categories as `[[doc.category]]` lists them, groups as `[[doc.group]]` does."""
    order: dict[tuple[str, str], list[Module]] = {}
    for module in site.module_list:
        order.setdefault((module.category, module.group), []).append(module)
    return [(category, group, members) for (category, group), members in order.items()]


def home(docs: Docs, site: Site) -> str:
    return "\n".join(
        [
            "# Jacket",
            "",
            intro(docs, "docs/README.md"),
            "",
            "## [Learn](Learn)",
            "",
            intro(docs, BOOK_FILE),
            "",
            f"## [{SPEC}]({SPEC})",
            "",
            first_paragraph(site.pages[SPEC].text),
            "",
            "## [Tools](Tools)",
            "",
            intro(docs, "docs/reference/tools.md"),
            "",
            "## [Standard library](Standard-library)",
            "",
            f"{docs.doc.get('description', '')} The full reference is on the [docs site]({SITE}).",
            "",
            "## Reports",
            "",
            *[f"- [{label}]({page})" for label, page in FOREIGN_LINKS],
            "",
        ]
    )


def sidebar(site: Site) -> str:
    """The wiki's `_Sidebar.md`: under each section, a line per group of its contents page, which lists the group's pages.

    The library has too many groups for a line each, so it has one per further category.
    """
    out = ["**[Home](Home)**"]
    for page in ("Learn", SPEC, "Tools"):
        titles = [plain(line[3:]) for line in site.pages[page].text.splitlines() if line.startswith("## ")]
        out += ["", f"**[{page}]({page})**", ""]
        out += [f"- [{title}]({page}#{anchor(title)})" for title in titles]
    out += ["", "**[Standard library](Standard-library)**", ""]
    # The page starts with the first category, which the section's own link opens.
    categories = list(dict.fromkeys(category for category, _, _ in stdlib_groups(site)))[1:]
    out += [f"- [{category}](Standard-library#{anchor(category)})" for category in categories]
    out += ["", "**Reports**", ""] + [f"- [{label}]({page})" for label, page in FOREIGN_LINKS]
    return "\n".join(out) + "\n"


def write_site(out: Path, files: dict[str, str]) -> list[str]:
    """Write the pages into `out` and remove the pages the docs no longer make, but never a foreign one. Returns the changed file names."""
    out.mkdir(parents=True, exist_ok=True)
    wanted = {name + ".md" for name in files}
    changed = []
    for existing in sorted(out.glob("*.md")):
        if existing.name not in wanted and existing.name not in FOREIGN_PAGES:
            existing.unlink()
            changed.append(existing.name)
    for name, text in files.items():
        file = out / (name + ".md")
        data = text.encode("utf-8")
        if not file.is_file() or file.read_bytes() != data:
            file.write_bytes(data)
            changed.append(file.name)
    return changed


def run_also(commands: list[str], wiki: Path) -> None:
    for command in commands:
        argv = [part.replace("{wiki}", str(wiki)) for part in shlex.split(command)]
        subprocess.run(argv, check=True, cwd=ROOT)


def git_environment(token: str) -> dict[str, str]:
    """The environment that gives git the token as an http header, so it appears in no argument, URL or output."""
    header = base64.b64encode(f"x-access-token:{token}".encode()).decode()
    return {
        **os.environ,
        "GIT_TERMINAL_PROMPT": "0",
        "GIT_CONFIG_COUNT": "1",
        "GIT_CONFIG_KEY_0": "http.https://github.com/.extraheader",
        "GIT_CONFIG_VALUE_0": f"AUTHORIZATION: basic {header}",
    }


def git(args: list[str], cwd: Path, env: dict[str, str], token: str = "") -> str:
    run = subprocess.run(["git", *args], cwd=cwd, env=env, capture_output=True, text=True, encoding="utf-8")
    if run.returncode:
        message = (run.stderr or run.stdout).strip()
        if token:
            message = message.replace(token, "***")
        raise SystemExit(f"git {args[0]} failed: {message}")
    return run.stdout


def push(files: dict[str, str], also: list[str]) -> None:
    """Clone the wiki, sync the pages into it, and push a commit `Sync from <short sha>` when something changed."""
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    if not token:
        raise SystemExit("--push needs GH_TOKEN or GITHUB_TOKEN with write access to the repository")
    env = git_environment(token)
    sha = subprocess.run(["git", "rev-parse", "--short=9", "HEAD"], cwd=ROOT, capture_output=True, text=True, encoding="utf-8").stdout.strip()
    with tempfile.TemporaryDirectory() as scratch:
        wiki = Path(scratch) / "wiki"
        clone = subprocess.run(["git", "clone", "--quiet", WIKI_CLONE_URL, str(wiki)], env=env, capture_output=True, text=True, encoding="utf-8")
        if clone.returncode:
            error = clone.stderr.replace(token, "***")
            if "not found" in error.lower():
                raise SystemExit(
                    f"{WIKI_CLONE_URL} does not exist yet. GitHub creates the wiki repository when the first page is saved: "
                    f"open {REPO_URL}/wiki, choose 'Create the first page', save it, and run this again.\n{error.strip()}"
                )
            raise SystemExit(f"could not clone the wiki: {error.strip()}")
        write_site(wiki, files)
        run_also(also, wiki)
        git(["add", "--all"], wiki, env)
        if not git(["status", "--porcelain"], wiki, env).strip():
            print("the wiki is up to date")
            return
        identity = ["-c", "user.name=github-actions[bot]", "-c", "user.email=41898282+github-actions[bot]@users.noreply.github.com"]
        git([*identity, "commit", "--quiet", "-m", f"Sync from {sha}"], wiki, env)
        # The benchmark and scheduled-check scripts push to the same wiki; their pages are other files, so a rebase is clean.
        for attempt in range(3):
            try:
                git(["push", "--quiet", "origin", "HEAD"], wiki, env, token)
                break
            except SystemExit:
                if attempt == 2:
                    raise
                git(["pull", "--rebase", "--quiet", "origin"], wiki, env, token)
        print(f"pushed Sync from {sha}")


def counts(site: Site) -> str:
    sections = ["Learn", SPEC, "Tools", "Standard library"]
    return ", ".join(f"{len(site.section(name))} {name}" for name in sections) + f", {len(site.pages)} pages in all"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--out", type=Path, help="write the page set into this folder")
    parser.add_argument("--push", action="store_true", help="clone the wiki, sync into it and push (needs GH_TOKEN or GITHUB_TOKEN)")
    add_jaic_argument(parser, profile="release", help="the jaic that prints the standard library's doc model (default: release build in the target dir)")
    parser.add_argument("--also", action="append", default=[], metavar="COMMAND", help="run after the pages are written, before they are committed; {wiki} is the folder")
    args = parser.parse_args()
    if not args.out and not args.push:
        parser.error("give --out DIR, --push, or both")
    site = build(ROOT, jaic=args.jaic)
    files = site.files()
    print(counts(site))
    if args.out:
        changed = write_site(args.out, files)
        run_also(args.also, args.out)
        print(f"{args.out}: {len(changed)} files changed")
    if args.push:
        push(files, args.also)


if __name__ == "__main__":
    main()
