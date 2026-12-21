import itertools
import tempfile
import unittest
from pathlib import Path

from sources import citations as cs
from sources.citations import Cite


def cite(key, locator="0:00:01", tier="spoken", date="2020-01-01", declaration="M.f"):
    return Cite(declaration, key, locator, tier, date)


class OrderTests(unittest.TestCase):
    def keys(self, cites, limit=cs.LIMIT):
        return [(c.key, c.locator) for c in cs.choose(cites, limit)]

    def test_importance_comes_before_date(self):
        cites = [cite("repo/a", "a.jai:1", "code", "2025-01-01"), cite("other", tier="public", date="2024-01-01"),
                 cite("screen", tier="screen", date="2019-01-01"), cite("own", tier="spoken", date="2018-01-01")]
        self.assertEqual([c.key for c in cs.choose(cites)], ["own", "screen", "other"])

    def test_all_four_tiers_order_spoken_screen_public_code(self):
        cites = [cite("c", "a:1", "code"), cite("p", tier="public"), cite("s", tier="screen"), cite("o", tier="spoken")]
        self.assertEqual([c.key for c in cs.ranked(cites)], ["o", "s", "p", "c"])

    def test_ties_go_to_the_newest_date_then_the_key(self):
        cites = [cite("b", date="2020-05-05"), cite("a", date="2020-05-05"), cite("c", date="2021-01-01"), cite("d", date="")]
        self.assertEqual([c.key for c in cs.ranked(cites)], ["c", "a", "b", "d"])

    def test_a_source_is_listed_once_before_any_is_listed_twice(self):
        cites = [cite("a", "0:00:01", date="2021-01-01"), cite("a", "0:00:09", date="2021-01-01"),
                 cite("b", "0:00:05", date="2020-01-01"), cite("c", "0:00:07", date="2019-01-01")]
        self.assertEqual(self.keys(cites), [("a", "0:00:01"), ("b", "0:00:05"), ("c", "0:00:07")])

    def test_a_second_place_in_a_source_fills_what_is_left(self):
        cites = [cite("a", "0:00:09"), cite("a", "0:00:01"), cite("b", "0:00:05", date="2019-01-01")]
        self.assertEqual(self.keys(cites), [("a", "0:00:01"), ("a", "0:00:09"), ("b", "0:00:05")])

    def test_the_cap_is_three(self):
        self.assertEqual(cs.LIMIT, 3)
        self.assertEqual(len(cs.choose([cite(f"k{i}") for i in range(7)])), 3)

    def test_the_same_citation_is_listed_once(self):
        self.assertEqual(len(cs.choose([cite("a"), cite("a")])), 1)

    def test_any_input_order_gives_the_same_choice(self):
        cites = [cite("a", tier="public", date="2020-01-01"), cite("a", "0:00:09", tier="public", date="2020-01-01"),
                 cite("b", tier="screen"), cite("c", "x.jai:4", "code", "2022-02-02"), cite("d"), cite("e", date="2021-01-01"),
                 cite("f", tier="screen", date="2023-03-03")]
        want = cs.choose(cites)
        for order in itertools.islice(itertools.permutations(cites), 200):
            self.assertEqual(cs.choose(list(order)), want)

    def test_the_line_lists_the_chosen_citations_in_order(self):
        cites = [cite("hn-post", "", "public"), cite("o/r", "src/a.jai:4", "code"), cite("jblow-x", "1:02:03")]
        self.assertEqual(cs.sources_line(cs.choose(cites)), "// Sources: [@jblow-x, 1:02:03], [@hn-post], [@o/r, src/a.jai:4]")


class ManifestTests(unittest.TestCase):
    def test_rows_are_sorted_and_written_once(self):
        text = cs.render([cite("b", declaration="M.z"), cite("a", declaration="M.z"), cite("a", declaration="M.a"), cite("a", declaration="M.a")])
        self.assertEqual(text.splitlines(), [
            '{"declaration": "M.a", "key": "a", "locator": "0:00:01", "tier": "spoken", "date": "2020-01-01"}',
            '{"declaration": "M.z", "key": "a", "locator": "0:00:01", "tier": "spoken", "date": "2020-01-01"}',
            '{"declaration": "M.z", "key": "b", "locator": "0:00:01", "tier": "spoken", "date": "2020-01-01"}'])

    def test_what_is_written_is_read_back(self):
        cites = [cite("a", "", "public", ""), cite("o/r", "a b.jai:3", "code", "2021-04-05")]
        self.assertEqual(sorted(cs.parse(cs.render(cites))), sorted(cites))

    def test_a_row_with_an_unknown_tier_or_a_missing_field_is_an_error(self):
        with self.assertRaises(ValueError):
            cs.parse('{"declaration": "M.f", "key": "k", "locator": "", "tier": "loud", "date": ""}\n')
        with self.assertRaises(ValueError):
            cs.parse('{"declaration": "M.f", "key": "k"}\n')

    def test_every_manifest_of_the_folder_is_loaded_in_any_order(self):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "code.jsonl").write_text(cs.render([cite("o/r", "a:1", "code")]), encoding="utf-8")
            (Path(d) / "ocr.jsonl").write_text(cs.render([cite("v", tier="screen")]), encoding="utf-8")
            (Path(d) / "notes.md").write_text("not a manifest", encoding="utf-8")
            self.assertEqual({c.key for c in cs.load(Path(d))}, {"o/r", "v"})

    def test_a_missing_folder_has_no_citations(self):
        self.assertEqual(cs.load(Path("/no/such/folder")), [])

    def test_problems_name_a_file_that_is_not_canonical(self):
        text = cs.render([cite("a")])
        self.assertEqual(cs.noncanonical("x.jsonl", text), [])
        self.assertEqual(len(cs.noncanonical("x.jsonl", text + text)), 1)
        self.assertEqual(len(cs.noncanonical("x.jsonl", text.replace('"spoken"', '"spoken" '))), 1)


if __name__ == "__main__":
    unittest.main()
