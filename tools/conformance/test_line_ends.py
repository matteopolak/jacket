"""Generated test data has the same bytes on every host: `Path.write_text` turns each `\\n` into `\\r\\n` on Windows
unless it is given `newline="\\n"`, and the Jai tests split what they read on `\\n` alone."""
import ast
import unittest
from pathlib import Path

ROOT = Path(__file__).parent


class LineEnds(unittest.TestCase):
    def test_every_write_text_names_its_line_end(self):
        found = []
        for path in sorted(ROOT.rglob("*.py")):
            if path.name.startswith("test_"):
                continue
            for node in ast.walk(ast.parse(path.read_text(encoding="utf-8"))):
                if (
                    isinstance(node, ast.Call)
                    and isinstance(node.func, ast.Attribute)
                    and node.func.attr == "write_text"
                    and not any(k.arg == "newline" for k in node.keywords)
                ):
                    found.append(f"{path.relative_to(ROOT)}:{node.lineno}")
        self.assertEqual(found, [])


if __name__ == "__main__":
    unittest.main()
