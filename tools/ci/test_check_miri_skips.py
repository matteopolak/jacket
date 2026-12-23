import tempfile
import unittest
from pathlib import Path

import check_miri_skips as check


class Sources(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.src = Path(directory.name)
        self.write("lib.rs", "pub mod records;\nmod deep;\nmod flat;\n")
        self.write("records.rs", "#[cfg(test)]\nmod tests {\n    #[test]\n    fn stays_small() {}\n}\n")
        self.write("deep/mod.rs", "#[cfg(test)]\nmod tests;\n")
        self.write("deep/tests.rs", "#[test]\nfn goes_far() {}\n")

        self.write("flat.rs", '#[cfg(test)]\n#[path = "flat_tests.rs"]\nmod tests;\n')
        self.write("flat_tests.rs", "#[test]\nfn moved_out() {}\n")

    def write(self, name, text):
        path = self.src / name
        path.parent.mkdir(exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def missing(self, name):
        return not check.named(self.src, name)

    def test_a_test_or_a_module_that_exists_is_found(self):
        for name in ("records::tests::stays_small", "deep::tests::goes_far", "flat::tests::moved_out", "records::", "deep::tests::"):
            with self.subTest(name):
                self.assertFalse(self.missing(name))

    def test_a_renamed_or_moved_test_is_not(self):
        for name in ("records::tests::stays_tiny", "records::tests::goes_far", "gone::", "records::other::"):
            with self.subTest(name):
                self.assertTrue(self.missing(name))


class Repository(unittest.TestCase):
    def test_every_skip_entry_names_a_test(self):
        self.assertEqual(check.problems(), [])


if __name__ == "__main__":
    unittest.main()
