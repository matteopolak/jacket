import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import check_stdlib_docs as docs

ROOT = Path("/repo")
OUTPUT = (
    "/repo/stdlib/M/module.jai\t1\tmodule\t\t0\t0\t/repo/stdlib/M/module.jai\t1\n"
    "/repo/stdlib/M/module.jai\t5\tprocedure\tf\t1\t0\t/repo/stdlib/M/module.jai\t5\n"
    "/repo/stdlib/M/module.jai\t9\tstruct\tS\t0\t0\t/repo/stdlib/M/module.jai\t9\n"
    "/repo/stdlib/M/module.jai\t12\tconstant\tLIMIT\t0\t0\t/repo/stdlib/M/module.jai\t12\n"
    "/repo/stdlib/Big/module.jai\t3\tprocedure\tg\t0\t0\t/repo/stdlib/Big/module.jai\t3\n"
    "/repo/stdlib/Big/module.jai\t7\talias\th\t0\t0\t/repo/stdlib/Big/module.jai\t7\n"
    "/repo/stdlib/Big/module.jai\t8\talias\ti\t1\t1\t/repo/stdlib/Impl/module.jai\t2\n"
)


def rows():
    parsed = docs.parse(OUTPUT, ROOT)
    return {
        Path("M"): [r for r in parsed if r["file"].startswith("stdlib/M/")],
        Path("Big"): [r for r in parsed if r["file"].startswith("stdlib/Big/")],
    }


class Records(unittest.TestCase):
    def test_records_become_rows_with_repo_relative_files(self):
        first = docs.parse(OUTPUT, ROOT)[1]
        self.assertEqual(
            first,
            {"file": "stdlib/M/module.jai", "line": 5, "kind": "procedure", "symbol": "f",
             "documented": True, "example": False,
             "docs_file": "stdlib/M/module.jai", "docs_line": 5},
        )

    def test_an_alias_names_the_file_and_line_that_hold_its_docs(self):
        alias = docs.parse(OUTPUT, ROOT)[-1]
        self.assertEqual((alias["docs_file"], alias["docs_line"]), ("stdlib/Impl/module.jai", 2))

    def test_undocumented_names_the_module_and_its_symbols(self):
        self.assertEqual(
            docs.undocumented(rows()),
            {"M", "M.S", "Big.g", "Big.h"},
        )

    def test_constants_variables_and_type_aliases_are_reported_but_not_required(self):
        self.assertNotIn("M.LIMIT", docs.undocumented(rows()))
        text = docs.report(rows(), examples=False, top=None, only="M")
        self.assertIn("stdlib/M/module.jai:12  constant LIMIT  no docs", text)


class Report(unittest.TestCase):
    def test_the_worst_module_comes_first(self):
        lines = docs.report(rows(), examples=False, top=None, only=None).splitlines()
        self.assertTrue(lines[0].lstrip().startswith("3  M"), lines)
        self.assertTrue(lines[1].lstrip().startswith("2  Big"), lines)
        self.assertEqual(lines[-1], "5 gaps in 2 modules")

    def test_examples_count_documented_items_without_one(self):
        text = docs.report(rows(), examples=True, top=1, only=None)
        self.assertIn("M", text.splitlines()[0])
        self.assertIn("1 without an example", text.splitlines()[0])

    def test_one_module_lists_each_gap_by_line(self):
        text = docs.report(rows(), examples=False, top=None, only="Big")
        self.assertIn("stdlib/Big/module.jai:3  procedure g  no docs", text)


if __name__ == "__main__":
    unittest.main()


class Binary(unittest.TestCase):
    def test_an_existing_binary_is_rebuilt_so_a_stale_one_never_lists_the_declarations(self):
        with tempfile.TemporaryDirectory() as target:
            binary = Path(target) / "jaic"
            binary.write_text("", encoding="utf-8")
            with mock.patch.dict(os.environ, {}, clear=False) as env, \
                    mock.patch.object(docs, "cargo_binary", return_value=binary), \
                    mock.patch.object(docs.subprocess, "run") as run:
                env.pop("JAIC", None)
                self.assertEqual(docs.jaic_binary(), binary)
        run.assert_called_once()
        self.assertEqual(run.call_args.args[0][:2], ["cargo", "build"])

    def test_a_given_binary_is_used_as_it_is(self):
        with mock.patch.dict(os.environ, {"JAIC": "/x/jaic"}), mock.patch.object(docs.subprocess, "run") as run:
            self.assertEqual(docs.jaic_binary(), Path("/x/jaic"))
        run.assert_not_called()
