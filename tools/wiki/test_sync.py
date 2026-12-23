"""Citations, links, page removal, the sidebar and determinism of tools/wiki/sync.py, on a small fixture repository."""

import re
import tempfile
import unittest
from pathlib import Path

import sync
from wiki_markdown import first_sentence, normalize_fences, page_name, rewrite_links

CODE = "# Code\n\n## tsoding/markut\n\nhttps://github.com/tsoding/markut\n\nCommit: abc123\n\n## someone/elsewhere\n\nhttps://codeberg.org/someone/elsewhere\n\nCommit: def456\n"
VIDEOS = "## jblow-stream-2019-06-12-color-animation-editor\n\nColor animation editor\n\nhttps://www.youtube.com/watch?v=VIDEO\n\nDate: 2019-06-12\n"
POSTS = "## hn-2015-jai-primer-1\n\nJai primer\n\nhttps://news.ycombinator.com/item?id=1\n"
SPECS = "## spec-dwarfstd-dwarf5\n\nDWARF 5\n\nhttps://dwarfstd.org/dwarf5std.html\n"
VIDEO = "jblow-stream-2019-06-12-color-animation-editor"

TOML = """
[doc]
path = "stdlib"
description = "API documentation for the library."

[[doc.category]]
name = "Standard library"
modules = ["stdlib/**"]

[[doc.category]]
name = "Extensions"
modules = ["stdlib/Extensions/**"]

[[doc.group]]
name = "Core"
modules = ["stdlib/Basic"]

[[doc.group]]
name = "Text"
modules = ["stdlib/Extensions/Json"]
"""

ARRAYS = (
    "# Arrays and slices\n\n"
    "An array has a count.[1][2]\n\n"
    "```jai\nx: [8] int;\n```\n\n"
    "## Cleanup\n\nA resizable array is freed with `defer`.[1]\n\n"
    "See [strings](strings.md), [tools](../../tools/jacket.md#run) and [the source](../../../crates/x/src/lib.rs).\n\n"
    f"[1]: @{VIDEO} 0:27:46\n[2]: @tsoding/markut src/main.jai:40\n"
)
INDEX = """
reserved = ["defer"]

[[group]]
dir = "types"
title = "Data"
pages = ["arrays", "strings"]

[keywords]
defer = "arrays#Cleanup"

[directives]

[symbols]
"""
FILES = {
    "jacket.toml": TOML,
    "docs/README.md": "# Documentation\n\nJacket is a toolchain.\n\nMore.\n",
    "docs/sources/code.md": CODE,
    "docs/sources/videos.md": VIDEOS,
    "docs/sources/posts.md": POSTS,
    "docs/sources/specs.md": SPECS,
    "docs/features.md": "# Features\n\nWhat it does.\n",
    "docs/reference/tools.md": "# Tools\n\n`jacket` runs the tools.\n",
    "docs/tools/jacket.md": "# jacket\n\nThe front door.\n\n## Changing it\n\nInternal notes.\n",
    "docs/book/README.md": "# Learn\n\nThe book.\n\n## Start\n\n1. [First look](first.md): a start.\n2. [Second](second.md): more.\n",
    "docs/book/first.md": "# First look\n\nRead [the second](second.md#part) and [the language](../spec/types/arrays.md).\n\n```jai program=calc/x.jai\nmain :: () {}\n```\n",
    "docs/book/second.md": "# Second\n\n## Part\n\nText.\n",
    "tools/spec/index.toml": INDEX,
    "docs/spec/types/arrays.md": ARRAYS,
    "docs/spec/types/strings.md": "# Strings\n\nA string is bytes.[1]\n\n## Freeing\n\nA string is freed with `defer` or by hand. Then `defer` again.\n\n[1]: @spec-dwarfstd-dwarf5 DW_TAG_member\n",
    "stdlib/Basic/module.jai": "",
    "stdlib/Extensions/Json/module.jai": "",
    "stdlib/Basic/internal/module.jai": "",
    "stdlib/Basic/tests/module.jai": "",
}
TOOLS = [("The toolchain", [sync.guide("docs/features.md", "Features"), sync.guide("docs/tools/jacket.md", "jacket")])]


def item(name, kind, docs):
    return {"name": name, "kind": kind, "docs": docs, "overloads": [], "experimental": False, "scope": []}


MODELS = {
    "Basic": {
        "docs": "The everyday toolbox. More text.\n\nSources: [@x](<https://example.com>)",
        "implicit": False,
        "parameters": [{"name": "DEBUG", "type": "", "default": "false", "doc": "Tracks | allocations."}],
        "items": [
            item("print", "procedure", "Writes text. See [to_json](jaidoc:Extensions/Json/to_json).\nSources: [@y]"),
            item("Thing", "struct", "A thing."),
            item("Bare", "constant", ""),
            {**item("hidden", "procedure", "Private."), "private": True},
        ],
    },
    "Extensions/Json": {"docs": "Encodes values.", "implicit": False, "parameters": [], "items": [item("to_json", "procedure", "Encodes.")]},
}


def repo(root: Path, files=FILES) -> Path:
    for name, text in files.items():
        file = root / name
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")
    return root


class Fixture(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = repo(Path(self.tmp.name) / "repo")

    def build(self):
        return sync.build(self.root, models=MODELS, tools=TOOLS)


class LinkTests(unittest.TestCase):
    PAGES = {"docs/spec/types/arrays.md": "Arrays-and-slices", "docs/book/first.md": "First-look"}

    def rewrite(self, text, source="docs/book/first.md"):
        return rewrite_links(text, source, self.PAGES, lambda path: path.endswith("examples"))

    def test_doc_links_become_page_links_with_their_fragment(self):
        self.assertEqual(self.rewrite("[a](../spec/types/arrays.md#x) [b](first.md)"), "[a](Arrays-and-slices#x) [b](First-look)")

    def test_other_repository_files_go_to_github(self):
        out = self.rewrite("[s](../../crates/x/lib.rs#L3) [e](../examples/) [t](../tools/a.md)")

        self.assertIn("(https://github.com/matteopolak/jacket/blob/main/crates/x/lib.rs#L3)", out)
        self.assertIn("(https://github.com/matteopolak/jacket/tree/main/docs/examples)", out)
        self.assertIn("(https://github.com/matteopolak/jacket/blob/main/docs/tools/a.md)", out)

    def test_images_are_raw_files(self):
        self.assertEqual(self.rewrite("![logo](../images/logo.svg)"), "![logo](https://raw.githubusercontent.com/matteopolak/jacket/main/docs/images/logo.svg)")

    def test_web_links_anchors_and_code_stay(self):
        text = "[w](https://example.com/a.md) [h](#here) `[c](first.md)`\n\n```\n[f](first.md)\n```"

        self.assertEqual(self.rewrite(text), text)

    def test_links_around_code_spans(self):
        self.assertEqual(self.rewrite("[`first`](first.md)"), "[`first`](First-look)")


class FenceTests(unittest.TestCase):
    def test_site_markup_becomes_plain_blocks(self):
        text = "```jai program=a/b.jai\nx\n```\n\n```jai example\ny\n```\n\n```diagnostic\nerror\n```\n\n```jai fixed\nz\n```\n"
        out = normalize_fences(text, "p.md")

        self.assertEqual(out, "```jai\nx\n```\n\n*Example*\n\n```jai\ny\n```\n\n*Diagnostic*\n\n```text\nerror\n```\n\n*Fixed*\n\n```jai\nz\n```\n")

    def test_a_console_block_shows_its_recorded_run_without_colour(self):
        text = "```console cwd=../x\n$ jacket test\n  PASS t\n```\n"
        runs = [[{"command": "jacket test", "output": "\x1b[1;32m  PASS\x1b[0m t"}]]

        self.assertEqual(normalize_fences(text, "p.md", runs), "```console\n$ jacket test\n  PASS t\n```\n")

    def test_a_console_block_that_differs_from_its_recording_fails(self):
        with self.assertRaisesRegex(ValueError, "differs from its recorded run"):
            normalize_fences("```console\n$ a\nold\n```\n", "p.md", [[{"command": "a", "output": "new"}]])


class TextTests(unittest.TestCase):
    def test_page_names(self):
        self.assertEqual(page_name("Arrays and slices"), "Arrays-and-slices")
        self.assertEqual(page_name("Default, named and optional arguments"), "Default,-named-and-optional-arguments")
        self.assertEqual(page_name("Extensions/Json module"), "Extensions-Json-module")

    def test_a_directive_is_named_in_words(self):
        self.assertEqual(page_name("`#modify`"), "modify-directive")
        self.assertEqual(page_name("#insert and body text"), "insert-directive-and-body-text")
        self.assertEqual(page_name("Scope values and #scope_* directives"), "Scope-values-and-scope-directives")

    def test_first_sentence(self):
        self.assertEqual(first_sentence("Writes text, e.g. to a file. Then more."), "Writes text, e.g. to a file.")


class PageTests(Fixture):
    def test_every_section_has_its_pages(self):
        site = self.build()

        self.assertEqual([p.name for p in site.section("Learn")], ["Learn", "First-look", "Second"])
        self.assertEqual(
            [p.name for p in site.section("Specification")],
            ["Specification", "Keyword-index", "Directive-index", "Operator-index", "Symbol-index", "Arrays-and-slices", "Strings"],
        )
        self.assertEqual([p.name for p in site.section("Standard library")], ["Basic-module", "Extensions-Json-module", "Standard-library"])
        self.assertEqual([p.name for p in site.section("Tools")], ["Features", "jacket", "Tools"])

    def test_a_spec_page_has_numbered_references_and_no_raw_citations(self):
        page = self.build().pages["Arrays-and-slices"].text

        self.assertIn("An array has a count.<sup>[\\[1\\]](#ref-1)</sup><sup>[\\[2\\]](#ref-2)</sup>", page)
        self.assertIn("## References\n\n1. <a id=\"ref-1\"></a>[Color animation editor (2019), at 0:27:46](https://www.youtube.com/watch?v=VIDEO&t=1666s)", page)
        self.assertIn("2. <a id=\"ref-2\"></a>[tsoding/markut, src/main.jai:40](https://github.com/tsoding/markut/blob/abc123/src/main.jai#L40)", page)
        self.assertNotIn("[@", page)
        self.assertIn("[strings](Strings)", page)
        self.assertIn("[tools](jacket#run)", page)
        self.assertNotIn("# Arrays and slices", page)

    def test_a_spec_page_has_a_breadcrumb_and_see_also_from_its_group(self):
        page = self.build().pages["Strings"].text

        self.assertTrue(page.startswith("[Specification](Specification) \u203a [Data](Specification#data) \u203a Strings\n\n"))
        keywords = self.build().pages["Keyword-index"].text
        self.assertTrue(keywords.startswith("[Specification](Specification) \u203a Keyword index\n\n"))
        self.assertNotIn("\u203a", self.build().pages["Specification"].text)
        self.assertIn("## See also\n\n- [Arrays and slices](Arrays-and-slices)\n- [Keyword index](Keyword-index)", page)

    def test_the_first_mention_of_a_keyword_in_a_section_links_to_where_it_is_defined(self):
        page = self.build().pages["Strings"].text

        self.assertIn("A string is freed with [`defer`](Arrays-and-slices#cleanup) or by hand. Then `defer` again.", page)

    def test_the_keyword_index_links_each_entry_with_its_first_sentence(self):
        page = self.build().pages["Keyword-index"].text

        self.assertIn("| [`defer`](Arrays-and-slices#cleanup) | A resizable array is freed with `defer`. | [Arrays and slices: Cleanup](Arrays-and-slices#cleanup) |", page)

    def test_the_contents_groups_the_topics(self):
        page = self.build().pages["Specification"].text

        self.assertIn("## Data\n\n- [Arrays and slices](Arrays-and-slices): An array has a count.", page)
        self.assertIn("- [Keyword index](Keyword-index): ", page)

    def test_the_spec_is_not_built_from_pages_that_disagree_with_its_index(self):
        (self.root / "docs/spec/types/lonely.md").write_text("# Lonely\n\nNo group.\n", encoding="utf-8")

        with self.assertRaisesRegex(SystemExit, "lonely.md is in no group"):
            self.build()

    def test_a_chapter_links_to_its_page_on_the_docs_site(self):
        page = self.build().pages["First-look"].text

        self.assertTrue(page.startswith("> Edit and run the programs of this chapter on [the docs site](https://jacket.matteopolak.com/learn/first)."))
        self.assertIn("[the second](Second#part)", page)
        self.assertIn("```jai\nmain :: () {}\n```", page)

    def test_a_split_guide_has_a_page_per_section_and_links_follow_their_anchor(self):
        (self.root / "docs/reference").mkdir(parents=True, exist_ok=True)
        (self.root / "docs/reference/rules.md").write_text(
            "# Rules\n\nEvery rule. See [one](#one).\n\n## One\n\nFirst kind.\n\n### rule_a\n\nLike [rule_b](#rule_b).\n\n"
            "## Two\n\n### rule_b\n\n```jai\n## not a heading\n```\n",
            encoding="utf-8",
        )
        (self.root / "docs/features.md").write_text("# Features\n\nSee [rule_b](reference/rules.md#rule_b).\n", encoding="utf-8")
        tools = [("Lint", [sync.guide("docs/features.md", "Features"), sync.guide("docs/reference/rules.md", "Rules", split=True)])]
        pages = sync.build(self.root, models=MODELS, tools=tools).pages

        self.assertIn("[one](One-rules)", pages["Rules"].text)
        self.assertNotIn("rule_a", pages["Rules"].text)
        self.assertTrue(pages["One-rules"].text.startswith("First kind.\n\n## rule_a"))
        self.assertIn("[rule_b](Two-rules#rule_b)", pages["One-rules"].text)
        self.assertIn("## not a heading", pages["Two-rules"].text)
        self.assertIn("[rule_b](Two-rules#rule_b)", pages["Features"].text)

    def test_maintainer_sections_stay_out(self):
        self.assertNotIn("Internal notes", self.build().pages["jacket"].text)

    def test_a_module_page_has_its_summary_declarations_and_a_docs_site_link(self):
        page = self.build().pages["Basic-module"].text

        self.assertIn("[Basic on the docs site](https://jacket.matteopolak.com/api/Basic)", page)
        self.assertIn("The everyday toolbox. More text.", page)
        self.assertNotIn("Sources", page)
        self.assertIn('#import "Basic";', page)
        self.assertIn("| `DEBUG` | `false` | Tracks \\| allocations. |", page)
        self.assertIn("| `print` | Writes text. |", page)
        self.assertIn("| `Thing` | A thing. |", page)
        self.assertIn("The docs site also lists 1 declaration that has no description.", page)
        self.assertNotIn("hidden", page)

    def test_doc_comment_links_go_to_wiki_pages(self):
        page = self.build().pages["Basic-module"].text

        self.assertNotIn("jaidoc:", page)

    def test_the_library_contents_page_links_what_a_summary_names(self):
        docs = "Reads [to_json](jaidoc:Extensions/Json/to_json)."
        page = sync.build(self.root, models={**MODELS, "Basic": {**MODELS["Basic"], "docs": docs}}, tools=TOOLS).pages["Standard-library"].text

        self.assertIn("Reads [to_json](Extensions-Json-module).", page)

    def test_the_library_contents_page_names_a_category_once(self):
        page = self.build().pages["Standard-library"].text

        headings = [line for line in page.splitlines() if line.startswith("#")]
        self.assertEqual(headings, ["# Standard library", "## Core", "## Extensions", "### Text"])

    def test_modules_skip_internal_and_tests_folders(self):
        self.assertEqual([m.id for m in self.build().module_list], ["Basic", "Extensions/Json"])

    def test_a_module_in_no_group_fails(self):
        (self.root / "stdlib" / "Lonely").mkdir()
        (self.root / "stdlib" / "Lonely" / "module.jai").write_text("", encoding="utf-8")

        with self.assertRaisesRegex(SystemExit, "no \\[\\[doc.group\\]\\] has the module stdlib/Lonely"):
            self.build()


class SidebarTests(Fixture):
    def test_each_section_lists_the_groups_of_its_contents_page(self):
        site = self.build()
        sidebar = site.pages["_Sidebar"].text
        order = [
            sidebar.index(mark)
            for mark in (
                "**[Home](Home)**",
                "**[Learn](Learn)**\n\n- [Start](Learn#start)",
                "**[Specification](Specification)**\n\n- [Indexes](Specification#indexes)\n- [Data](Specification#data)",
                "**[Tools](Tools)**",
                "**[Standard library](Standard-library)**\n\n- [Extensions](Standard-library#extensions)",
                "**Reports**\n\n- [Benchmarks](Benchmarks)\n- [Scheduled checks](Scheduled-checks)",
            )
        ]

        self.assertEqual(order, sorted(order))
        self.assertNotIn("(Specification-", sidebar)
        for page, fragment in re.findall(r"\]\(([\w-]+)#([\w-]+)\)", sidebar):
            headings = [sync.anchor(line[3:]) for line in site.pages[page].text.splitlines() if line.startswith("## ")]

            self.assertIn(fragment, headings)

    def test_home_is_made_of_the_docs_own_intros(self):
        home = self.build().pages["Home"].text

        self.assertIn("Jacket is a toolchain.", home)
        self.assertNotIn("More.", home)
        self.assertIn("## [Learn](Learn)\n\nThe book.", home)
        self.assertIn("[Benchmarks](Benchmarks)", home)
        self.assertIn("[Scheduled checks](Scheduled-checks)", home)


class OutputTests(Fixture):
    def test_stale_pages_are_removed_but_foreign_pages_stay(self):
        out = Path(self.tmp.name) / "wiki"
        out.mkdir()
        (out / "Old-page.md").write_text("old", encoding="utf-8")
        (out / "Scheduled-checks.md").write_text("another script's", encoding="utf-8")
        (out / "Benchmarks.md").write_text("bench", encoding="utf-8")
        (out / "benchmarks").mkdir()
        (out / "benchmarks" / "a.md").write_text("run", encoding="utf-8")
        (out / "image.png").write_text("not a page", encoding="utf-8")

        changed = sync.write_site(out, self.build().files())

        self.assertIn("Old-page.md", changed)
        self.assertFalse((out / "Old-page.md").exists())
        self.assertEqual((out / "Scheduled-checks.md").read_text(encoding="utf-8"), "another script's")
        self.assertEqual((out / "Benchmarks.md").read_text(encoding="utf-8"), "bench")
        self.assertEqual((out / "benchmarks" / "a.md").read_text(encoding="utf-8"), "run")
        self.assertTrue((out / "image.png").exists())
        self.assertTrue((out / "Home.md").is_file())
        self.assertTrue((out / "_Sidebar.md").is_file())

    def test_a_second_sync_changes_nothing_and_output_is_byte_identical(self):
        first, second = Path(self.tmp.name) / "a", Path(self.tmp.name) / "b"
        sync.write_site(first, self.build().files())
        sync.write_site(second, self.build().files())

        self.assertEqual(sync.write_site(first, self.build().files()), [])
        names = sorted(p.name for p in first.glob("*.md"))
        self.assertEqual(names, sorted(p.name for p in second.glob("*.md")))
        for name in names:
            self.assertEqual((first / name).read_bytes(), (second / name).read_bytes())

    def test_the_token_is_only_in_the_environment(self):
        env = sync.git_environment("secret-token")

        self.assertEqual(env["GIT_CONFIG_KEY_0"], "http.https://github.com/.extraheader")
        self.assertNotIn("secret-token", env["GIT_CONFIG_VALUE_0"])


class RepositoryTests(unittest.TestCase):
    """The pages are built from this repository's own docs, so a guide that moved or lost its title fails here."""

    def test_every_tool_guide_is_a_titled_doc_of_the_repository(self):
        root = Path(sync.ROOT)

        for group, guides in sync.TOOL_GROUPS:
            for guide in guides:
                path = root / guide.path

                self.assertTrue(guide.path.startswith("docs/") and guide.path.endswith(".md"), f"{group}: {guide.path} is not a doc")
                self.assertTrue(path.is_file(), f"{group}: {guide.path} does not exist")
                self.assertTrue(path.read_text(encoding="utf-8").startswith("# "), f"{guide.path} has no `# ` title")

    def test_the_wiki_builds_from_the_repository(self):
        root = Path(sync.ROOT)
        found = sync.modules(root, sync.Docs(root).doc)
        models = {name: {"docs": "A module.", "implicit": False, "parameters": [], "items": []} for name in (m.id for m in found)}

        site = sync.build(root, models=models)

        self.assertIn("Tools", site.pages)


if __name__ == "__main__":
    unittest.main()
