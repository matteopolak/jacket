import tempfile
import unittest
from pathlib import Path

import check_format_free as check


class FormatFree(unittest.TestCase):
    def run_case(self, files):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "stdlib" / "Extensions"
            for name, text in files.items():
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text, encoding="utf-8")
            return check.problems(root)

    def test_a_public_free_in_a_format_module_is_reported(self):
        errors = self.run_case({
            "Json/module.jai": "free_json :: (value: *$T) {}\n",
            "Json/value.jai": "free :: (value: *Json_Value) {}\n",
        })
        self.assertEqual(len(errors), 1)
        self.assertIn("Json/value.jai:1", errors[0])

    def test_a_private_free_is_allowed(self):
        self.assertEqual(self.run_case({
            "Toml/module.jai": "free_toml :: (value: *$T) {}\n#scope_module\nfree :: (doc: *Toml_Document) {}\n",
        }), [])

    def test_a_scope_that_returns_to_export_counts_again(self):
        errors = self.run_case({
            "Csv/module.jai": "free_csv :: (value: *$T) {}\n#scope_file\n#scope_export\nfree :: (r: *Csv_Record) {}\n",
        })
        self.assertEqual(len(errors), 1)

    def test_a_module_without_a_format_release_is_not_checked(self):
        self.assertEqual(self.run_case({"Image/module.jai": "free :: (image: *Image) {}\n"}), [])

    def test_tests_are_not_checked(self):
        self.assertEqual(self.run_case({
            "Json/module.jai": "free_json :: (value: *$T) {}\n",
            "Json/tests/a.jai": "free :: (value: *Json_Value) {}\n",
        }), [])

    def test_the_listed_exception_stays_allowed(self):
        self.assertEqual(self.run_case({
            "Csv/module.jai": "free_csv :: (value: *$T) {}\nfree :: (r: *Csv_Reader) {}\n",
        }), [])

    def test_the_repository_has_none(self):
        self.assertEqual(check.problems(), [])


if __name__ == "__main__":
    unittest.main()
