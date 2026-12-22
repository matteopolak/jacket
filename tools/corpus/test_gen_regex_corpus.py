"""gen_regex_corpus.py builds its reference program itself, and says how to install Rust when it cannot."""

import os
import subprocess
import sys
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "gen_regex_corpus.py"


class Prerequisites(unittest.TestCase):
    def test_a_missing_cargo_names_how_to_install_rust(self):
        env = dict(os.environ, PATH=os.devnull)
        result = subprocess.run([sys.executable, str(SCRIPT)], capture_output=True, text=True, env=env, encoding="utf-8")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("cargo", result.stderr)
        self.assertIn("rustup.rs", result.stderr)

    def test_the_program_is_found_when_cargo_builds_for_a_named_target(self):
        host = next(line.split(": ")[1] for line in subprocess.run(["rustc", "-vV"], capture_output=True, text=True, check=True, encoding="utf-8").stdout.splitlines() if line.startswith("host: "))
        os.environ["CARGO_BUILD_TARGET"] = host
        self.addCleanup(os.environ.pop, "CARGO_BUILD_TARGET")
        sys.path.insert(0, str(SCRIPT.parent))
        import gen_regex_corpus

        self.assertTrue(gen_regex_corpus.build_reference().is_file())

    def test_the_output_is_a_folder_of_the_output_directory(self):
        sys.path.insert(0, str(SCRIPT.parent))
        import gen_regex_corpus

        self.assertEqual(gen_regex_corpus.output_file().name, "differential_cases.jai")
        self.assertEqual(gen_regex_corpus.output_file().parent.name, "regex-differential")


if __name__ == "__main__":
    unittest.main()
