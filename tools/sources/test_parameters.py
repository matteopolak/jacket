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
            (root / "M" / "m.jai").write_text(SOURCE)
            rows = [
                {"module": "M", "name": "copy_bytes", "kind": "procedure", "declared_file": "M/m.jai", "declared_line": 2, "passed": ["from", "count", "zero"]},
                {"module": "M", "name": "copy_bytes", "kind": "procedure", "declared_file": "M/m.jai", "declared_line": 2, "passed": ["from", "count"]},
                {"module": "M", "name": "other", "kind": "constant", "declared_file": "M/m.jai", "declared_line": 2},
            ]
            references = root / "references.jsonl"
            references.write_text("".join(json.dumps(row) + "\n" for row in rows))
            table = ps.collect(references, root)

            self.assertEqual(len(table), 1)
            self.assertEqual(table[0]["calls"], 2)
            self.assertEqual(ps.unused(table[0]), ["label"])


if __name__ == "__main__":
    unittest.main()
