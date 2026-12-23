import tempfile
import unittest
from pathlib import Path

import check_repo_paths as paths


class Mentions(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        (self.root / "tools").mkdir()
        (self.root / "tools/real.py").write_text("", encoding="utf-8")
        (self.root / "docs").mkdir()
        (self.root / "docs/a.md").write_text("", encoding="utf-8")

    def check(self, text, **kw):
        return paths.check_text("x", text, root=self.root, **kw)

    def test_existing_path_passes_and_missing_path_fails(self):
        self.assertEqual(self.check("see `tools/real.py`."), [])
        self.assertEqual(self.check("see `tools/Real.py`."), ["x: missing path tools/Real.py"])
        self.assertEqual(
            self.check("see tools/gone.py#anchor"), ["x: missing path tools/gone.py"]
        )

    def test_globs_placeholders_and_generated_paths_are_skipped(self):
        self.assertEqual(
            self.check(
                "tools/*.py tools/<name>.py target/x docs/{a,b}.md corpus/upstream/y"
            ),
            [],
        )

    def test_doc_links_resolve_against_the_doc(self):
        docs = self.root / "docs"
        self.assertEqual(
            self.check("[a](a.md#top) [w](https://x/y.md) [p](print)", doc_dir=docs), []
        )
        self.assertEqual(self.check("[b](b.md)", doc_dir=docs), ["x: dead link b.md"])
        self.assertEqual(self.check("```md\n[b](b.md)\n```", doc_dir=docs), [])

    def test_docs_ignore_module_relative_test_paths(self):
        self.assertEqual(
            self.check("run tests/codec.jai", doc_dir=self.root / "docs"), []
        )

    def test_slash_header_is_read_only_for_typescript(self):
        text = "#!/usr/bin/env node\n// see tools/a.ts\n\n// and tools/b.ts\nimport x;\n// tools/c.ts\n"
        head = paths.header(text, slashes=True)
        self.assertIn("tools/a.ts", head)
        self.assertIn("tools/b.ts", head)
        self.assertNotIn("tools/c.ts", head)
        self.assertNotIn("tools/a.ts", paths.header(text))

    def test_header_stops_after_the_docstring(self):
        text = '#!/usr/bin/env python3\n"""Uses tools/a.py.\n\nMore."""\nimport x  # tools/b.py\n'
        self.assertIn("tools/a.py", paths.header(text))
        self.assertNotIn("tools/b.py", paths.header(text))


class Symbols(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        src = self.root / "crates/my-crate/src"
        (src / "inner").mkdir(parents=True)
        (self.root / "crates/my-crate/Cargo.toml").write_text("", encoding="utf-8")
        (src / "lib.rs").write_text("pub mod inner;\npub use inner::Reexported;\npub const LIMIT: u32 = 1;\n", encoding="utf-8")
        (src / "inner.rs").write_text("mod deep;\npub struct Thing;\nimpl Thing { pub fn method(&self) {} }\n", encoding="utf-8")
        (src / "inner/deep.rs").write_text("pub fn found() {}\n", encoding="utf-8")
        self.crates = paths.crate_roots(self.root)

    def check(self, text):
        return paths.check_symbols("x.md", text, self.crates)

    def test_modules_items_and_members_resolve(self):
        self.assertEqual(
            self.check("`my_crate::inner::Thing::method` `my_crate::LIMIT` `my_crate::inner`"), []
        )
        self.assertEqual(self.check("`my_crate::Reexported` `my_crate::inner::{Thing, deep}`"), [])

    def test_a_missing_name_is_reported_with_the_part_that_is_missing(self):
        self.assertEqual(
            self.check("`my_crate::inner::Gone`"),
            ["x.md: `my_crate::inner::Gone` does not resolve: no `Gone`"],
        )
        self.assertEqual(
            self.check("`my_crate::inner::Thing::renamed`"),
            ["x.md: `my_crate::inner::Thing::renamed` does not resolve: no `renamed`"],
        )

    def test_other_crates_and_code_blocks_are_ignored(self):
        self.assertEqual(self.check("`std::fmt::Gone` `serde::Gone`\n```\n`my_crate::Gone`\n```"), [])


class Index(unittest.TestCase):
    def test_a_page_no_index_links_is_reported(self):
        with tempfile.TemporaryDirectory() as scratch:
            docs = Path(scratch) / "docs"
            (docs / "sub").mkdir(parents=True)
            (docs / "README.md").write_text("[sub](sub/) [a](a.md)", encoding="utf-8")
            (docs / "a.md").write_text("", encoding="utf-8")
            (docs / "sub/README.md").write_text("[b](b.md)", encoding="utf-8")
            (docs / "sub/b.md").write_text("", encoding="utf-8")
            (docs / "sub/lost.md").write_text("", encoding="utf-8")
            self.assertEqual(
                paths.check_index(Path(scratch)),
                ["docs/sub/lost.md: not listed in docs/README.md (or an index page it links)"],
            )


class CitedDocs(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        (self.root / "docs").mkdir()
        (self.root / "docs/a.md").write_text("", encoding="utf-8")

    def test_a_doc_page_cited_from_code_must_exist(self):
        text = "// see docs/a.md and docs/gone.md#top, `docs/{x}.md`, docs/*.md\n"
        self.assertEqual(
            paths.check_cited_docs("src/x.rs", text, root=self.root),
            ["src/x.rs: cites missing doc docs/gone.md"],
        )

    def test_a_path_must_match_the_case_of_the_file(self):
        (self.root / "docs/README.md").write_text("", encoding="utf-8")
        self.assertEqual(
            paths.check_cited_docs("src/x.rs", "docs/README.md", root=self.root), []
        )
        self.assertEqual(
            paths.check_cited_docs("src/x.rs", "docs/readme.md", root=self.root),
            ["src/x.rs: cites missing doc docs/readme.md"],
        )
        self.assertEqual(
            paths.check_text("x", "tools/Real.py", root=self.root),
            ["x: missing path tools/Real.py"],
        )

    def test_a_line_marked_as_a_fixture_cites_no_page(self):
        text = '("docs/gone.md", ""), // repo-paths: fixture\n// docs/missing.md\n'
        self.assertEqual(
            paths.check_cited_docs("src/x.rs", text, root=self.root),
            ["src/x.rs: cites missing doc docs/missing.md"],
        )

    def test_pages_the_doc_tools_test_with_are_not_checked(self):
        self.assertEqual(
            paths.check_cited_docs("src/x.rs", "docs/reference/a.md", root=self.root), []
        )


class Repository(unittest.TestCase):
    def test_docs_and_tool_headers_name_existing_paths(self):
        self.assertEqual(paths.run(), [])


if __name__ == "__main__":
    unittest.main()
