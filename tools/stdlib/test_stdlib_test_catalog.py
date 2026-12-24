import tempfile
import unittest
from pathlib import Path

from stdlib import stdlib_test_catalog as catalog


class Directives(unittest.TestCase):
    def write(self, root, relative, text):
        path = root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def test_directives_at_the_end_of_a_file_refine_its_case(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = self.write(
                Path(temporary),
                "a.jai",
                "main :: () {}\n\n// test.interpreter_only: true\n"
                '// test.unsupported_modes: ["wasm-interp"]\n',
            )

            self.assertEqual(
                catalog.directives(path),
                {"interpreter_only": True, "unsupported_modes": ["wasm-interp"]},
            )

    def test_a_source_line_after_the_directives_does_not_hide_them(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = self.write(
                Path(temporary),
                "a.jai",
                "main :: () {}\n\n// test.required_os: [\"linux\"]\n"
                "// Ours: the layout jaic uses\n// Cites: a public project\n",
            )

            self.assertEqual(catalog.directives(path), {"required_os": ["linux"]})

    def test_the_cpus_of_an_only_line_hold_for_the_case(self):
        with tempfile.TemporaryDirectory() as temporary:
            for line, cpus in (
                ("// test: only(.X64, reason = \"`#asm`\")", ["x64"]),
                ("// test: timeout(30) only(.LINUX,.X64,.ARM64)", ["x64", "arm64"]),
                ("// test: only(.LINUX, reason = \"no .X64\")", []),
                ("main :: () {}", []),
            ):
                path = self.write(Path(temporary), "a.jai", line + "\n")

                self.assertEqual(catalog.required_cpus(path), cpus, line)

        case = {"required_cpu": ["x64", "arm64"]}

        self.assertIn("x64/arm64 CPU", catalog.unavailable_reason(case, "wasm-interp"))
        self.assertIsNone(catalog.unavailable_reason(case, "native", "linux-arm64"))

    def test_a_comment_in_the_program_is_not_a_directive(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = self.write(
                Path(temporary), "a.jai", "// test.interpreter_only: true\nmain :: () {}\n"
            )

            self.assertEqual(catalog.directives(path), {})

    def test_an_unknown_duplicate_or_malformed_directive_is_an_error(self):
        with tempfile.TemporaryDirectory() as temporary:
            for text in (
                "// test.nonsense: 1\n",
                "// test.mode: \"a\"\n// test.mode: \"b\"\n",
                "// test.mode: check-fail\n",
            ):
                path = self.write(Path(temporary), "a.jai", "main :: () {}\n" + text)

                with self.assertRaises(ValueError):
                    catalog.directives(path)

    def test_a_sub_directory_file_is_a_case_only_with_directives(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            base = root / "tests/spec"
            self.write(base, "top.jai", "main :: () {}\n")
            self.write(base, "negative/bad.jai", 'x\n// test.mode: "check-fail"\n')
            self.write(base, "support/helper.jai", "helper :: () {}\n")

            found = {case["id"]: case for case in catalog.entries(root)}

            self.assertEqual(set(found), {"spec/top", "spec/negative/bad"})
            self.assertEqual(found["spec/negative/bad"]["mode"], "check-fail")


if __name__ == "__main__":
    unittest.main()
