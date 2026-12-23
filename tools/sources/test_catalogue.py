import json
import tempfile
import unittest
from pathlib import Path

from sources import catalogue, merge
from sources.citations import Cite


def cite(repo, commit="c1", path="a.jai", line=3, via="compiler"):
    return merge.Cite("https://github.com/" + repo, commit, path, line, via)


class KeyTests(unittest.TestCase):
    def test_a_key_is_owner_and_repository(self):
        keys = catalogue.assign_keys({}, ["https://github.com/Tsoding/markut@abc"])
        self.assertEqual(keys, {"https://github.com/Tsoding/markut@abc": "tsoding/markut"})

    def test_existing_ids_keep_their_keys_and_new_ones_follow(self):
        existing = {"https://github.com/o/b@2": "o/b"}
        keys = catalogue.assign_keys(existing, ["https://github.com/o/z@9", "https://github.com/o/b@2"])
        self.assertEqual(keys, {"https://github.com/o/b@2": "o/b", "https://github.com/o/z@9": "o/z"})

    def test_a_second_commit_of_one_repository_gets_its_own_key(self):
        keys = catalogue.assign_keys({"https://github.com/o/a@1111111122": "o/a"}, ["https://github.com/o/a@2222222233"])
        self.assertEqual(keys["https://github.com/o/a@2222222233"], "o/a-2222222233")

    def test_an_id_that_is_no_longer_cited_stays(self):
        existing = {"https://github.com/o/gone@1": "o/gone"}
        self.assertEqual(catalogue.assign_keys(existing, []), existing)

    def test_the_same_inputs_give_the_same_keys(self):
        ids = ["https://github.com/o/%s@1" % n for n in "dcba"]
        self.assertEqual(catalogue.assign_keys({}, ids), catalogue.assign_keys({}, reversed(ids)))


class RenderTests(unittest.TestCase):
    def test_each_key_has_a_heading_with_the_url_and_the_commit(self):
        text = catalogue.render_code_md({"https://github.com/o/r@abc123": "o/r", "https://github.com/o/s@def": "o/s"})
        self.assertIn("## o/r\n\nhttps://github.com/o/r\n\nCommit: abc123\n", text)
        self.assertLess(text.index("## o/r\n"), text.index("## o/s\n"))


class BuildTests(unittest.TestCase):
    def test_citations_name_the_declaration_key_place_and_date(self):
        with tempfile.TemporaryDirectory() as d:
            keys_path = Path(d) / "keys.json"
            keys_path.write_text(json.dumps({"https://github.com/o/r@c1": "o/r"}), encoding="utf-8")
            selection = {("Math", "sqrt"): [cite("o/r", line=7), cite("o/t", commit="c2", via="token")]}
            pushed = {"https://github.com/o/r": (False, "2024-05-06T07:08:09Z"), "https://github.com/o/t": (True, "")}
            keys, cites = catalogue.build(selection, keys_path, lambda url: pushed[url])
            self.assertEqual(keys["https://github.com/o/t@c2"], "o/t")
            self.assertEqual(cites, [
                Cite("Math.sqrt", "o/r", "a.jai:7", "code", "2024-05-06"),
                Cite("Math.sqrt", "o/t", "a.jai:3", "code", ""),
            ])


if __name__ == "__main__":
    unittest.main()
