"""The Color and Ease generators write expected values with exact_math, never the machine's C library.

`math.sin`, `math.exp` and a float `**` call libm, whose last bit differs between operating systems, so
the tables would change from one machine to the next.
"""

import ast
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
LIBM = {"sin", "cos", "tan", "asin", "acos", "atan", "atan2", "exp", "expm1", "log", "log2", "log10", "log1p",
        "pow", "hypot", "sinh", "cosh", "tanh", "cbrt", "exp2"}


def offences(path):
    tree = ast.parse(path.read_text(encoding="utf-8"))
    found = []
    for node in ast.walk(tree):
        if isinstance(node, ast.Attribute) and isinstance(node.value, ast.Name) and node.value.id == "math" and node.attr in LIBM:
            found.append(f"{path.parent.name}/generate.py:{node.lineno}: math.{node.attr}")
        if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Pow):
            found.append(f"{path.parent.name}/generate.py:{node.lineno}: a power with **")
    return found


class ExactGenerators(unittest.TestCase):
    def test_color_uses_no_libm(self):
        self.assertEqual(offences(HERE / "color" / "generate.py"), [])

    def test_ease_uses_no_libm(self):
        self.assertEqual(offences(HERE / "ease" / "generate.py"), [])


if __name__ == "__main__":
    unittest.main()
