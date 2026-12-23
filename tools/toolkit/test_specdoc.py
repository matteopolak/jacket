"""Citations as numbered references, heading anchors, and the spec's groups, indexes and links (toolkit/specdoc), on a small fixture."""

import tempfile
import unittest
from pathlib import Path

from toolkit.specdoc.citations import (
    Catalogue,
    CitationError,
    link_references,
    reference_item,
    reference_problems,
    references,
    split_references,
    to_inline,
    to_numbered,
)
from toolkit.specdoc.markdown import headings
from toolkit.specdoc.spec import SITE, WIKI, Spec, check_links, mentions

CODE = "# Code\n\n## tsoding/markut\n\nhttps://github.com/tsoding/markut\n\nCommit: abc123\n\n## someone/elsewhere\n\nhttps://codeberg.org/someone/elsewhere\n\nCommit: def456\n"
VIDEOS = "## jblow-stream-2019-06-12-color-animation-editor\n\nColor animation editor\n\nhttps://www.youtube.com/watch?v=VIDEO\n\nDate: 2019-06-12\nAuthor: jblow\n"
POSTS = "## hn-2015-jai-primer-1\n\nJai primer\n\nhttps://news.ycombinator.com/item?id=1\n"
SPECS = "## spec-dwarfstd-dwarf5\n\nDWARF 5\n\nhttps://dwarfstd.org/dwarf5std.html\n"
VIDEO = "jblow-stream-2019-06-12-color-animation-editor"
CATALOGUE = Catalogue(CODE, VIDEOS, POSTS, SPECS)


def mark(number: int) -> str:
    return f"[{number}]"


def numbered(text: str):
    """The text and the references of a page written in the model's form (`Text. [@key, place]`)."""
    page = to_numbered(text)
    parsed = split_references(page)
    return link_references(parsed.body, {n for n, _, _ in parsed.entries}, mark), references(parsed, CATALOGUE, "p.md")


class CitationTests(unittest.TestCase):
    def test_code_goes_to_the_line_at_the_catalogued_commit(self):
        text, refs = numbered("Text. [@tsoding/markut, src/main.jai:40]")

        self.assertEqual(text, "Text.[1]\n")
        self.assertEqual(refs[0].url, "https://github.com/tsoding/markut/blob/abc123/src/main.jai#L40")
        self.assertEqual(refs[0].label, "tsoding/markut, src/main.jai:40")

    def test_other_forges_and_escaped_paths(self):
        _, refs = numbered("Text. [@someone/elsewhere, a b.jai:7]")

        self.assertEqual(refs[0].url, "https://codeberg.org/someone/elsewhere/src/commit/def456/a%20b.jai#L7")

    def test_a_video_starts_at_the_cited_second_and_a_range_at_its_start(self):
        text, refs = numbered(f"Text. [@{VIDEO}, 1:02:03] [@{VIDEO}, 5:07-6:00]")

        self.assertEqual(text, "Text.[1][2]\n")
        self.assertEqual([r.url for r in refs], ["https://www.youtube.com/watch?v=VIDEO&t=3723s", "https://www.youtube.com/watch?v=VIDEO&t=307s"])
        self.assertEqual(refs[0].label, "Color animation editor (jblow, 2019), at 1:02:03")

    def test_posts_and_specs_go_to_their_page(self):
        _, refs = numbered("A. [@hn-2015-jai-primer-1] [@spec-dwarfstd-dwarf5, DW_TAG_member]")

        self.assertEqual([r.url for r in refs], ["https://news.ycombinator.com/item?id=1", "https://dwarfstd.org/dwarf5std.html"])

    def test_numbers_run_through_the_page_and_a_repeated_source_keeps_its_number(self):
        text = "One. [@tsoding/markut, a.jai:1]\n\nTwo. [@tsoding/markut, a.jai:2] [@tsoding/markut, a.jai:1]\n\n- Item. [@tsoding/markut, a.jai:3]\n"
        out, refs = numbered(text)

        self.assertEqual(out, "One.[1]\n\nTwo.[2][1]\n\n- Item.[3]\n")
        self.assertEqual([r.number for r in refs], [1, 2, 3])

    def test_code_is_left_alone(self):
        text = "```\nSources: [@tsoding/markut, a.jai:1]\n```\n\nUse `[@tsoding/markut, a.jai:1]` literally.\n"

        self.assertEqual(numbered(text), (text, []))

    def test_an_unknown_key_fails_naming_the_line(self):
        with self.assertRaisesRegex(CitationError, r"p\.md:5: .*no-such-key"):
            numbered("Fine.\n\nText. [@no-such-key, 1:00]\n")

    def test_a_reference_line_escapes_what_would_read_as_markup(self):
        catalogue = Catalogue(CODE, "## a-b\n\nA <version> [x]\n\nhttps://www.youtube.com/watch?v=V\n", POSTS, SPECS)
        parsed = split_references(to_numbered("T. [@a-b, 0:01]"))
        refs = references(parsed, catalogue, "p.md")

        self.assertEqual(reference_item(refs[0], lambda n: "{#r} "), "1. {#r} [A \\<version\\> \\[x\\], at 0:01](https://www.youtube.com/watch?v=V&t=1s)")


class NumberingTests(unittest.TestCase):
    def test_a_page_in_the_models_form_and_the_stored_form_convert_both_ways(self):
        inline = "One. [@a-b, 0:01] [@c-d]\n\nTwo. [@c-d] [@a-b, 0:02]\n\n```\nx [@a-b, 0:01] y[1]\n```\n"
        stored = "One.[1][2]\n\nTwo.[2][3]\n\n```\nx [@a-b, 0:01] y[1]\n```\n\n[1]: @a-b 0:01\n[2]: @c-d\n[3]: @a-b 0:02\n"

        self.assertEqual(to_numbered(inline), stored)
        self.assertEqual(to_inline(stored), inline)

    def test_a_page_that_cites_nothing_has_no_list(self):
        self.assertEqual(to_numbered("Text `a[1]`.\n"), "Text `a[1]`.\n")
        self.assertEqual(split_references("Text.\n").entries, [])

    def test_the_list_is_what_ends_the_page_and_a_place_with_spaces_stays_whole(self):
        parsed = split_references("Text.[1]\n\n[1]: @o/r src/a b.jai:3\n\n")

        self.assertEqual(parsed.body, "Text.[1]\n")
        self.assertEqual([(n, c.key, c.location, line) for n, c, line in parsed.entries], [(1, "o/r", "src/a b.jai:3", 3)])

    def problems(self, text: str) -> list[str]:
        return reference_problems(split_references(text), "p.md")

    def test_a_consistent_page_has_no_problems(self):
        self.assertEqual(self.problems("A.[1][2] B.[1]\n\n[1]: @a 1\n[2]: @b\n"), [])

    def test_numbering_that_does_not_follow_the_text_is_reported_with_its_line(self):
        out = self.problems("A.[2]\n\nB.[1][4]\n\n[1]: @a 1\n[2]: @a 2\n[3]: @a 3\n[4]: @a 1\n[4]: @b\n")

        self.assertIn("p.md:1: [2] comes before [1]: numbers run in order of first appearance", out)
        self.assertIn("p.md:7: [3] is defined and never used", out)
        self.assertIn("p.md:8: [4] repeats [1]: one source and place has one number", out)
        self.assertIn("p.md:9: the reference [4] is defined twice", out)
        self.assertIn("p.md:3: [4] comes before [3]: numbers run in order of first appearance", out)

    def test_a_number_with_no_line_is_reported(self):
        self.assertEqual(self.problems("A.[1] and a link [2](x.md) and `[3]`.\n"), ["p.md:1: [1] has no line `[1]: @key location` at the end of the page"])


class HeadingTests(unittest.TestCase):
    def test_a_repeated_heading_gets_the_anchor_github_gives_it(self):
        found = headings("# T\n\n## Forms\n\n```\n## Forms\n```\n\n## Forms\n\n### `Forms`\n")

        self.assertEqual([h.anchor for h in found], ["t", "forms", "forms-1", "forms-2"])


INDEX = """
reserved = ["defer", "using"]
not-directives = ["#nothing"]

[[group]]
dir = "core"
title = "Core"
pages = ["defer", "using"]

[keywords]
defer = "defer#Syntax"
using = "using"

[directives]
"#run" = "using#Forms"

[operators.Arithmetic]
"+" = "using#Forms"

[symbols]
"::" = "defer"
"""
DEFER = (
    "# defer\n\nThe `defer` statement runs later.[1]\n\n## Syntax\n\nA `defer` is followed by one statement; see `using` and `#run`. `using` again.\n\n"
    "```jai\ndefer x :: 1;\n```\n\n## Later\n\nMentions `using` once. More `using`.\n\n[1]: @hn-2015-jai-primer-1\n"
)
USING = "# using\n\nThe `using` keyword.\n\n## Forms\n\nWrite `using x` with `#run` and `a + b`, but not `a += b`. Also `defer` and `defer`.\n"


def spec_of(root: Path, files: dict[str, str] | None = None, index: str = INDEX) -> Spec:
    files = {
        "tools/spec/index.toml": index,
        "docs/spec/core/defer.md": DEFER,
        "docs/spec/core/using.md": USING,
        "docs/sources/code.md": CODE,
        "docs/sources/videos.md": VIDEOS,
        "docs/sources/posts.md": POSTS,
        "docs/sources/specs.md": SPECS,
        **(files or {}),
    }
    for name, text in {k: v for k, v in files.items() if v is not None}.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text, encoding="utf-8")
    return Spec.load(root)


class SpecTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def spec(self, **kwargs) -> Spec:
        return spec_of(self.root, **kwargs)

    def test_a_consistent_spec_has_no_problems(self):
        self.assertEqual(self.spec().problems(), [])

    def test_a_page_in_no_group_and_a_group_page_that_does_not_exist_are_problems(self):
        out = self.spec(index=INDEX.replace('pages = ["defer", "using"]', 'pages = ["defer", "gone"]')).problems()

        self.assertTrue(any("using.md is in no group" in p for p in out), out)
        self.assertTrue(any("lists gone.md" in p for p in out), out)

    def test_an_entry_that_points_nowhere_is_a_problem(self):
        for entry, wrong in (('defer = "defer#Syntax"', 'defer = "defer#Nowhere"'), ('defer = "defer#Syntax"', 'defer = "missing"'), ('defer = "defer#Syntax"', 'defer = "defer#Later"')):
            out = self.spec(index=INDEX.replace(entry, wrong)).problems()

            self.assertTrue(any("[keywords] defer" in p for p in out), (wrong, out))

    def test_a_section_that_never_writes_the_term_is_not_its_definition(self):
        out = self.spec(index=INDEX.replace('"#run" = "using#Forms"', '"#run" = "defer#Later"')).problems()

        self.assertTrue(any("[directives] #run" in p for p in out), out)

    def test_a_keyword_a_page_uses_needs_an_entry_and_so_does_a_directive(self):
        out = self.spec(index=INDEX.replace('defer = "defer#Syntax"\n', "").replace('"#run" = "using#Forms"', "")).problems()

        self.assertTrue(any("the keyword `defer` is used in" in p for p in out), out)
        self.assertTrue(any("the directive `#run` is used in" in p for p in out), out)

    def test_a_name_listed_as_not_a_directive_needs_no_entry(self):
        out = self.spec(files={"docs/spec/core/using.md": USING + "\nSee `#nothing`.\n"}).problems()

        self.assertEqual(out, [])

    def test_an_operator_a_page_writes_as_code_needs_an_entry_unless_it_is_listed_as_not_an_operator(self):
        page = USING + "\nThe `*=` form and the `++` form, but not `a *= b`.\n"
        out = self.spec(files={"docs/spec/core/using.md": page}).problems()

        self.assertTrue(any("the operator `*=` is used in using" in p for p in out), out)
        self.assertTrue(any("the operator `++` is used in using" in p for p in out), out)

        listed = INDEX.replace('not-directives = ["#nothing"]', 'not-directives = ["#nothing"]\nnot-operators = ["++"]')
        listed = listed.replace('"+" = "using#Forms"', '"+" = "using#Forms"\n"*=" = "using#Forms"')
        page = page.replace("Write `using x`", "Write `*=` and `using x`")
        self.assertEqual(self.spec(index=listed, files={"docs/spec/core/using.md": page}).problems(), [])

        both = listed.replace('not-operators = ["++"]', 'not-operators = ["++", "+"]')
        self.assertTrue(any("+ is both defined and in not-operators" in p for p in self.spec(index=both).problems()))

    def test_a_symbol_is_not_found_in_a_longer_operator(self):
        self.assertTrue(mentions(["Use `a + b`."], "+", ""))
        self.assertFalse(mentions(["Use `a += b`."], "+", ""))
        self.assertTrue(mentions(["Use `x == y`."], "==", ""))
        self.assertFalse(mentions(["Use `x == y`."], "=", ""))
        self.assertFalse(mentions(["Use `defers`."], "defer", ""))
        self.assertTrue(mentions(["Use `#run` here."], "#run", ""))

    def test_the_first_mention_in_a_section_links_to_the_definition_not_to_its_own_page(self):
        files = self.spec().render("site")

        self.assertIn("see [`using`](using.md#forms) and [`#run`](using.md#forms). `using` again.", files["core/defer.md"])
        self.assertIn("Mentions [`using`](using.md#forms) once. More `using`.", files["core/defer.md"])
        self.assertIn("Also [`defer`](defer.md#syntax) and `defer`.", files["core/using.md"])
        self.assertNotIn("[`using`](using.md#forms)", files["core/using.md"])

    def test_a_topic_has_see_also_and_references_and_no_breadcrumb(self):
        page = self.spec().render("site")["core/defer.md"]

        self.assertIn("runs later.[\\[1\\]](#ref-1)\n\n## Syntax", page)
        self.assertNotIn("›", page)
        self.assertIn("## See also\n\n- [using](using.md)\n- [Keyword index](../index-keywords.md)", page)
        self.assertIn("## References\n\n1. {#ref-1} [Jai primer](https://news.ycombinator.com/item?id=1)", page)

    def test_the_wiki_writes_its_marks_as_html(self):
        page = self.spec().render("wiki")["core/defer.md"]

        self.assertIn("runs later.<sup>[\\[1\\]](#ref-1)</sup>", page)
        self.assertIn('1. <a id="ref-1"></a>[Jai primer]', page)

    def test_the_indexes_list_each_entry_with_the_first_sentence_of_its_section(self):
        files = self.spec().render("site")

        self.assertIn("| [`defer`](core/defer.md#syntax) | A `defer` is followed by one statement; see `using` and `#run`. | [defer: Syntax](core/defer.md#syntax) |", files["index-keywords.md"])
        self.assertIn("| [`#run`](core/using.md#forms) |", files["index-directives.md"])
        self.assertIn("## Arithmetic\n\n| Operator | Summary | Defined in |", files["index-operators.md"])
        self.assertIn("| [`::`](core/defer.md#syntax) |", files["index-symbols.md"])
        self.assertLess(files["index-keywords.md"].index("`defer`"), files["index-keywords.md"].index("`using`"))

    def test_the_contents_lists_the_indexes_then_each_group_with_its_pages(self):
        contents = self.spec().render("site")["README.md"]

        self.assertIn("## Indexes\n\n- [Keyword index](index-keywords.md)", contents)
        self.assertIn("## Core\n\n- [defer](core/defer.md): The `defer` statement runs later.\n- [using](core/using.md): The `using` keyword.\n", contents)

    def test_links_that_lead_nowhere_are_found(self):
        files = {"a.md": "# A\n\n[ok](b.md#x) [bad page](c.md) [bad anchor](b.md#y) [self](#a) [web](https://e.com/c.md)\n", "b.md": "# B\n\n## X\n"}

        self.assertEqual(check_links(files), ["a.md: the link c.md names a page that does not exist", "a.md: the link b.md#y names a heading that does not exist"])

    def test_a_link_out_of_the_folder_goes_to_github_on_the_site_and_stays_relative_on_the_wiki(self):
        files = {"docs/spec/core/using.md": USING + "\nSee [it](../../extensions/x.md#y).\n"}
        spec = self.spec(files=files)

        self.assertIn("(https://github.com/matteopolak/jacket/blob/main/docs/extensions/x.md#y)", spec.render("site")["core/using.md"])
        self.assertIn("(../../extensions/x.md#y)", spec.render("wiki")["core/using.md"])

    def test_pages_of_other_groups_are_reached_through_the_parent_folder(self):
        index = INDEX.replace('pages = ["defer", "using"]', 'pages = ["defer"]\n\n[[group]]\ndir = "more"\ntitle = "More"\npages = ["using"]')
        spec = self.spec(index=index, files={"docs/spec/core/using.md": None, "docs/spec/more/using.md": USING})
        files = spec.render("site")

        self.assertEqual(spec.problems(), [])
        self.assertIn("see [`using`](../more/using.md#forms) and [`#run`](../more/using.md#forms)", files["core/defer.md"])
        self.assertIn("- [using](more/using.md): The `using` keyword.", files["README.md"])
        self.assertEqual(check_links(files), [])

    def test_a_page_name_used_in_two_folders_is_a_problem(self):
        self.spec(files={"docs/spec/other/using.md": USING})
        out = self.spec().problems()

        self.assertTrue(any("another page has the same name" in p for p in out), out)

    def test_a_key_the_catalogue_lacks_stops_the_build_with_its_file_and_line(self):
        out = self.spec(files={"docs/spec/core/using.md": USING + "\nMore.[1]\n\n[1]: @no-such-key 0:01\n"}).problems()

        self.assertEqual(out, ["docs/spec/core/using.md:11: the source catalogue has no key `no-such-key`"])

    def test_the_generated_pages_are_stale_until_they_are_written_again(self):
        spec = self.spec()
        folder = self.root / "docs/spec"

        self.assertEqual(len(spec.stale(folder)), 5)
        for name, text in spec.generated().items():
            (folder / name).write_text(text, encoding="utf-8")
        self.assertEqual(spec.stale(folder), [])
        (folder / "README.md").write_text("# Old\n", encoding="utf-8")
        self.assertEqual(spec.stale(folder), ["docs/spec/README.md is out of date; run `python3 tools/spec/build.py --write`"])

    def test_flavors(self):
        self.assertEqual(SITE.mark(2), "[\\[2\\]](#ref-2)")
        self.assertEqual(WIKI.target(2), '<a id="ref-2"></a>')


if __name__ == "__main__":
    unittest.main()
