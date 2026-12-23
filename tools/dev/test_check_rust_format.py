"""The Rust format check and `dev.py fmt` reach the sources that a macro declares as modules."""
import subprocess
import tempfile
import unittest
from pathlib import Path

import check_rust_format


class RustSourcesTests(unittest.TestCase):
    def test_a_module_that_only_a_macro_declares_is_listed(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "crates" / "a" / "src" / "rules").mkdir(parents=True)
            (root / "crates" / "a" / "src" / "lib.rs").write_text("macro_rules! m { ($n:ident) => { mod $n; }; }\nm!(found);\n", encoding="utf-8")
            (root / "crates" / "a" / "src" / "found.rs").write_text("fn  f( ) { }\n", encoding="utf-8")
            (root / "crates" / "a" / "src" / "rules" / "other.rs").write_text("", encoding="utf-8")
            (root / "README.md").write_text("", encoding="utf-8")
            subprocess.run(["git", "init", "-q"], cwd=root, check=True)
            subprocess.run(["git", "add", "-A"], cwd=root, check=True)
            self.assertEqual(check_rust_format.rust_sources(root),
                             ["crates/a/src/found.rs", "crates/a/src/lib.rs", "crates/a/src/rules/other.rs"])


if __name__ == "__main__":
    unittest.main()
