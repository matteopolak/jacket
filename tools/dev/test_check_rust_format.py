"""The Rust format check and `dev.py fmt` reach the sources that a macro declares as modules."""
import subprocess
import tempfile
import unittest
from pathlib import Path

import check_rust_format
from toolkit import rust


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


class RustfmtCommandTests(unittest.TestCase):
    def test_many_files_are_split_into_command_lines_windows_can_start(self):
        # Windows refuses a command line over 32767 characters (WinError 206).
        files = [f"crates/some-crate/src/a/rather/deep/folder/file_{n:04}.rs" for n in range(2000)]
        commands = rust.rustfmt_commands(["--check"], files)
        self.assertGreater(len(commands), 1)
        self.assertLess(max(len(subprocess.list2cmdline(command)) for command in commands), 32767)
        start = len(rust.rustfmt_command("--check"))
        self.assertEqual([file for command in commands for file in command[start:]], files)
        self.assertTrue(all(command[:start] == rust.rustfmt_command("--check") for command in commands))

    def test_a_few_files_are_one_command(self):
        self.assertEqual(rust.rustfmt_commands(["--check"], ["a.rs", "b.rs"]),
                         [rust.rustfmt_command("--check", "a.rs", "b.rs")])


if __name__ == "__main__":
    unittest.main()
