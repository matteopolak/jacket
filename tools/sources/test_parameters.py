import json
import tempfile
import unittest
from pathlib import Path

from sources import parameters as ps

SOURCE = """\
// Header comment.
copy_bytes :: (using from: *u8, count: int, zero := false, label: string = "x", extra: ..Any) -> int {
    return 0;
}

pick :: inline (f: (int, int) -> int, fallback: int = (1 + 2)) {
}
"""


class ParseTests(unittest.TestCase):
    def test_names_and_defaults(self):
        found = ps.header_parameters(SOURCE, 2)
        self.assertEqual(
            [(p.name, p.has_default) for p in found],
            [("from", False), ("count", False), ("zero", True), ("label", True), ("extra", False)],
        )

    def test_nested_brackets_and_inline(self):
        found = ps.header_parameters(SOURCE, 6)
        self.assertEqual([(p.name, p.has_default) for p in found], [("f", False), ("fallback", True)])

    def test_a_line_that_is_not_a_procedure_gives_none(self):
        self.assertIsNone(ps.header_parameters(SOURCE, 1))
        self.assertIsNone(ps.header_parameters(SOURCE, 99))


class CollectTests(unittest.TestCase):
    def test_only_unpassed_defaults_are_reported(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "M").mkdir()
            (root / "M" / "m.jai").write_text(SOURCE, encoding="utf-8")
            rows = [
                {"module": "M", "name": "copy_bytes", "kind": "procedure", "declared_file": "M/m.jai", "declared_line": 2, "passed": ["from", "count", "zero"]},
                {"module": "M", "name": "copy_bytes", "kind": "procedure", "declared_file": "M/m.jai", "declared_line": 2, "passed": ["from", "count"]},
                {"module": "M", "name": "other", "kind": "constant", "declared_file": "M/m.jai", "declared_line": 2},
            ]
            references = root / "references.jsonl"
            references.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
            table = ps.collect(references, root)

            self.assertEqual(len(table), 1)
            self.assertEqual(table[0]["calls"], 2)
            self.assertEqual(ps.unused(table[0]), ["label"])


class ScanTests(unittest.TestCase):
    def test_comments_and_strings_do_not_count(self):
        text = 'a :: 1; // read(x = 1)\n/* nested /* read(y = 2) */ read(z = 3) */\ns := "read(w = 4)";\n'
        self.assertEqual(ps.call_arguments(text, {"read"}), [])

    def test_here_strings_are_blanked(self):
        text = "t :: #string END\nread(q = 1)\nEND\nread(r = 2);\n"
        self.assertEqual(ps.call_arguments(text, {"read"}), [("read", ["r = 2"])])

    def test_nested_calls_and_commas_in_arguments(self):
        text = 'read(path, make(a, b = 2), "x, y", zero_terminated = true);\n'
        calls = ps.call_arguments(text, {"read", "make"})
        self.assertEqual(calls[0], ("read", ["path", " make(a, b = 2)", ' "    "', " zero_terminated = true"]))
        self.assertEqual(calls[1], ("make", ["a", " b = 2"]))

    def test_a_declaration_is_not_a_call(self):
        self.assertEqual(ps.call_arguments("read :: (a: int) {}\n", {"read"}), [])

    def test_comparison_is_not_a_named_argument(self):
        parameters = ps.header_parameters(SOURCE, 2)
        passes = ps.textual_passes(parameters, [["a == b", "c"]])
        self.assertEqual(dict(passes), {"from": 1, "count": 1})

    def test_named_and_positional_uses(self):
        parameters = ps.header_parameters(SOURCE, 2)
        passes = ps.textual_passes(parameters, [["p", "n", "label = \"y\""], ["p", "n", "false"]])
        self.assertEqual(dict(passes), {"from": 2, "count": 2, "zero": 1, "label": 1})

    def test_collect_counts_corpus_calls_that_do_not_compile(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "M").mkdir()
            (root / "M" / "m.jai").write_text(SOURCE, encoding="utf-8")
            (root / "code").mkdir()
            (root / "code" / "a.jai").write_text("main :: () { copy_bytes(p, 1, label = \"z\"); }\n", encoding="utf-8")
            row = {"module": "M", "name": "copy_bytes", "kind": "procedure", "declared_file": "M/m.jai", "declared_line": 2, "passed": ["from", "count"]}
            references = root / "references.jsonl"
            references.write_text(json.dumps(row) + "\n", encoding="utf-8")

            self.assertEqual(ps.unused(ps.collect(references, root)[0]), ["zero", "label"])
            self.assertEqual(ps.unused(ps.collect(references, root, root / "code")[0]), ["zero"])


if __name__ == "__main__":
    unittest.main()
