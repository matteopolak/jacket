import tempfile
import unittest
from pathlib import Path

from generators import generate_doc_since as since


class DocSinceTests(unittest.TestCase):
    def test_render_and_read_round_trip(self):
        seen = {("String", "split"): "-", ("String", "join"): "0.2.0", ("Basic", "log"): "0.2.0"}
        text = since.render(["v0.1.0", "v0.2.0"], seen)
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "since.tsv"
            path.write_text(text, encoding="utf-8")
            covered, back = since.read(path)
        self.assertEqual(covered, ["v0.1.0", "v0.2.0"])
        self.assertEqual(back, seen)

    def test_a_missing_file_covers_nothing(self):
        self.assertEqual(since.read(Path("/nonexistent/since.tsv")), ([], {}))

    def test_the_checked_in_file_is_well_formed(self):
        covered, seen = since.read(since.TARGET)
        self.assertTrue(covered and seen)
        self.assertEqual(covered, sorted(covered, key=lambda t: tuple(map(int, t[1:].split(".")))))


class CheckTests(unittest.TestCase):
    def test_a_covered_tag_that_was_deleted_from_the_checkout_is_fine(self):
        self.assertEqual(since.problems(["v0.1.0", "v0.2.0", "v0.3.0"], ["v0.2.0", "v0.3.0"]), ([], []))

    def test_a_covered_tag_newer_than_the_oldest_here_must_exist(self):
        errors, _ = since.problems(["v0.1.0", "v0.2.0", "v0.4.0"], ["v0.2.0", "v0.3.0"])
        self.assertEqual(len(errors), 1)
        self.assertIn("v0.4.0", errors[0])

    def test_a_skipped_tag_is_an_error(self):
        errors, _ = since.problems(["v0.2.0", "v0.4.0"], ["v0.2.0", "v0.3.0", "v0.4.0"])
        self.assertEqual(len(errors), 1)
        self.assertIn("skips", errors[0])

    def test_tags_newer_than_the_file_are_only_a_note(self):
        errors, notes = since.problems(["v0.2.0"], ["v0.2.0", "v0.3.0"])
        self.assertEqual((errors, len(notes)), ([], 1))

    def test_a_file_without_a_covers_line_is_an_error(self):
        self.assertEqual(len(since.problems([], ["v0.2.0"])[0]), 1)


if __name__ == "__main__":
    unittest.main()
