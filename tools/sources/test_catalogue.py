import json
import tempfile
import unittest
from pathlib import Path

from sources import catalogue, merge


def cite(repo, commit="c1", path="a.jai", line=3, via="compiler"):
    return merge.Cite("https://github.com/" + repo, commit, path, line, via)


class KeyTests(unittest.TestCase):
    def test_existing_ids_keep_their_numbers_and_new_ones_follow(self):
        existing = {"https://github.com/o/b@2": "code-7", "https://github.com/o/a@1": "code-2"}
        keys = catalogue.assign_keys(existing, ["https://github.com/o/z@9", "https://github.com/o/a@1", "https://github.com/o/c@3"])
        self.assertEqual(keys["https://github.com/o/b@2"], "code-7")
        self.assertEqual(keys["https://github.com/o/a@1"], "code-2")
        self.assertEqual(keys["https://github.com/o/c@3"], "code-8")
        self.assertEqual(keys["https://github.com/o/z@9"], "code-9")

    def test_an_id_that_is_no_longer_cited_stays(self):
        existing = {"https://github.com/o/gone@1": "code-1"}
        self.assertEqual(catalogue.assign_keys(existing, []), existing)

    def test_the_same_inputs_give_the_same_keys(self):
        ids = ["https://github.com/o/%s@1" % n for n in "dcba"]
        self.assertEqual(catalogue.assign_keys({}, ids), catalogue.assign_keys({}, reversed(ids)))


class RenderTests(unittest.TestCase):
    def test_each_key_has_a_heading_with_the_url_and_the_commit(self):
        text = catalogue.render_code_md({"https://github.com/o/r@abc123": "code-1", "https://github.com/o/s@def": "code-10"})
        self.assertIn("## code-1\n\nhttps://github.com/o/r\n\nCommit: abc123\n", text)
        self.assertLess(text.index("## code-1\n"), text.index("## code-10\n"))


class BuildTests(unittest.TestCase):
    def test_citations_name_the_key_path_line_and_source(self):
        with tempfile.TemporaryDirectory() as d:
            keys_path = Path(d) / "keys.json"
            keys_path.write_text(json.dumps({"https://github.com/o/r@c1": "code-5"}))
            selection = {("Math", "sqrt"): [cite("o/r", line=7), cite("o/t", commit="c2", via="token")]}
            keys, citations = catalogue.build(selection, keys_path)
            self.assertEqual(keys["https://github.com/o/t@c2"], "code-6")
            self.assertEqual(citations["Math:sqrt"], [
                {"key": "code-5", "path": "a.jai", "line": 7, "via": "compiler"},
                {"key": "code-6", "path": "a.jai", "line": 3, "via": "token"},
            ])


if __name__ == "__main__":
    unittest.main()
