import json
import re
import tempfile
import unittest
from pathlib import Path

from spec import sections, write_spec


def claim(cid, subject, start="0:10:00", text="Defer runs at scope exit.", confidence="high", source="v1", date=None):
    return {"id": cid, "kind": "semantics", "subject": subject, "claim": text, "confidence": confidence, "quote": "q",
            "category": "jblow-talks",
            "cite": {"source": "transcript", "source_id": source, "start": start, "end": start, "date": date,
                     "title": "T", "url": f"https://www.youtube.com/watch?v={source}"}}


SECTIONS = [sections.Section("defer", "defer", "The `defer` statement.", 1, subject=(re.compile(r"defer"),))]
WHERE = {"defer": "statements"}
KEYS = {"youtube:v1": "jblow-talk-2019-05-01-language-design", "youtube:v2": "jblow-talk-2019-06-02-metaprogramming"}


class FakeModel:
    def __init__(self, answers):
        self.answers = list(answers)
        self.calls = []

    def __call__(self, system, user):
        if system.startswith("You edit one page"):
            self.merges = getattr(self, "merges", []) + [user]
            return user.split("\n\nYour previous answer")[0]
        self.calls.append(user)
        return self.answers.pop(0)


GOOD = "## Order\n\n`defer` runs at scope exit. [@jblow-talk-2019-05-01-language-design, 0:10:00]\n=== DROPPED ===\nb vague\n"


class RunTests(unittest.TestCase):
    def run_once(self, claims, model, state, out, **kw):
        return write_spec.run(claims, KEYS, SECTIONS, model, state, out, where=WHERE, **kw)

    def test_a_section_is_written_then_left_alone_until_its_claims_change(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d)
            claims = [claim("a", "defer"), claim("b", "defer", text="Defer is useful.", start="0:11:00")]
            model = FakeModel([GOOD])
            state = self.run_once(claims, model, {}, out)
            self.assertEqual(len(model.calls), 1)
            page = (out / "statements" / "defer.md").read_text(encoding="utf-8")
            self.assertTrue(page.startswith("# defer\n\nThe `defer` statement.\n\n## Order"))
            self.assertEqual({k: state["sections"]["defer"][k] for k in ("claims", "used", "rules", "citations", "dropped")},
                             {"claims": 2, "used": 1, "rules": 1, "citations": 1, "dropped": {"vague": 1}})
            self.assertTrue(page.endswith("\n\n[1]: @jblow-talk-2019-05-01-language-design 0:10:00\n"), page)
            self.assertIn("scope exit.[1]\n", page)

            again = FakeModel([])
            self.run_once([claim("a", "defer"), claim("b", "defer", text="Defer is useful.", start="0:11:00")], again, state, out)
            self.assertEqual(again.calls, [])

            newer = FakeModel([GOOD])
            more = claims + [claim("c", "defer", text="Defer nests.", start="0:12:00")]
            self.run_once(more, newer, state, out)
            self.assertEqual(len(newer.calls), 1)

    def test_a_filled_date_counts_as_a_change(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d)
            state = self.run_once([claim("a", "defer")], FakeModel([GOOD]), {}, out)
            model = FakeModel([GOOD])
            self.run_once([claim("a", "defer", date="2018-02-05")], model, state, out)
            self.assertEqual(len(model.calls), 1)

    def test_a_failing_answer_is_asked_again_with_the_problems_then_kept_out(self):
        bad = "`defer` runs at scope exit.\n=== DROPPED ===\n"
        with tempfile.TemporaryDirectory() as d:
            out = Path(d)
            model = FakeModel([bad, GOOD])
            state = self.run_once([claim("a", "defer"), claim("b", "defer")], model, {}, out)
            self.assertEqual(len(model.calls), 2)
            self.assertIn("no citation", model.calls[1])
            self.assertNotIn("failed", state["sections"]["defer"])

            out2 = Path(d) / "second"
            stubborn = FakeModel([bad, bad, bad])
            failed = self.run_once([claim("a", "defer")], stubborn, {}, out2)
            self.assertEqual(len(stubborn.calls), 3)
            self.assertTrue(failed["sections"]["defer"]["failed"])
            self.assertNotIn("hash", failed["sections"]["defer"])
            self.assertFalse((out2 / "statements" / "defer.md").exists())

    def test_a_failed_section_keeps_its_old_hash_and_page(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d)
            state = self.run_once([claim("a", "defer")], FakeModel([GOOD]), {}, out)
            old = (out / "statements" / "defer.md").read_text(encoding="utf-8")
            stubborn = FakeModel(["no citation here\n", "no citation here\n"])
            new = self.run_once([claim("a", "defer"), claim("z", "defer", text="More.", start="0:30:00")], stubborn, state, out, attempts=2)
            self.assertEqual(new["sections"]["defer"]["hash"], state["sections"]["defer"]["hash"])
            self.assertEqual((out / "statements" / "defer.md").read_text(encoding="utf-8"), old)

    def test_only_and_dry_run(self):
        with tempfile.TemporaryDirectory() as d:
            model = FakeModel([GOOD])
            state = self.run_once([claim("a", "defer")], None, {}, Path(d))
            self.assertEqual(state["sections"], {})
            self.assertEqual(list(Path(d).iterdir()), [])
            self.assertRaises(SystemExit, write_spec.run, [claim("a", "defer")], KEYS, SECTIONS, FakeModel([GOOD]), {}, Path(d) / "x", where={})
            self.run_once([claim("a", "defer")], model, {}, Path(d), only={"nothing"})
            self.assertEqual(model.calls, [])

    def test_a_section_with_only_dropped_claims_writes_no_page(self):
        with tempfile.TemporaryDirectory() as d:
            state = self.run_once([claim("a", "defer")], FakeModel(["=== DROPPED ===\na vague\n"]), {}, Path(d))
            self.assertFalse((Path(d) / "statements" / "defer.md").exists())
            self.assertEqual(state["sections"]["defer"]["dropped"], {"vague": 1})


class ShrinkTests(unittest.TestCase):
    """A rewrite never keeps a page that states far fewer rules than the section had before."""

    run_once = RunTests.run_once

    def test_a_page_that_loses_rules_is_asked_again_and_then_kept_out(self):
        three = ("## Order\n\n`defer` runs at scope exit. [@jblow-talk-2019-05-01-language-design, 0:10:00] "
                 "`defer` nests. [@jblow-talk-2019-05-01-language-design, 0:11:00] "
                 "`defer` runs last first. [@jblow-talk-2019-05-01-language-design, 0:12:00]\n=== DROPPED ===\n")
        claims = [claim("a", "defer"), claim("b", "defer", start="0:11:00", text="Nesting."), claim("c", "defer", start="0:12:00", text="Order.")]
        with tempfile.TemporaryDirectory() as d:
            out = Path(d)
            state = self.run_once(claims, FakeModel([three]), {}, out)
            self.assertEqual(state["sections"]["defer"]["rules"], 3)
            old = (out / "statements" / "defer.md").read_text(encoding="utf-8")
            model = FakeModel([GOOD, GOOD, GOOD])
            new = self.run_once(claims, model, state, out, force=True)
            self.assertEqual(len(model.calls), 3)
            self.assertIn("the page states 1 rules", model.calls[1])
            self.assertTrue(new["sections"]["defer"]["failed"])
            self.assertEqual((out / "statements" / "defer.md").read_text(encoding="utf-8"), old)

    def test_a_merge_that_drops_most_of_the_draft_is_not_taken(self):
        draft = "## Order\n\n" + " ".join(f"Rule {n} holds. [@jblow-talk-2019-05-01-language-design, 0:1{n}:00]" for n in range(4)) + "\n"
        claims = [claim(str(n), "defer", start=f"0:1{n}:00", text=f"Rule {n}.") for n in range(4)]
        cut = "## Order\n\nRule 0 holds. [@jblow-talk-2019-05-01-language-design, 0:10:00]\n"
        write_spec.attach_keys(claims, KEYS)
        outcome = write_spec.merge(claims, draft, lambda system, user: cut, "merge", 1)
        self.assertTrue(outcome.problems)
        self.assertEqual(outcome.body, draft)


class CodeClaimTests(unittest.TestCase):
    def test_a_code_claim_cites_its_repository_and_line(self):
        code = {**claim("a", "defer"), "category": "code"}
        code["cite"] = {"source": "code", "source_id": "https://github.com/o/r@abc", "line": "src/a.jai:7"}
        keys = {"https://github.com/o/r@abc": "o/r"}
        write_spec.attach_keys([code], keys)
        self.assertEqual(code["cite_text"], "[@o/r, src/a.jai:7]")


    def test_a_code_claim_is_never_dropped_as_a_duplicate_of_a_video(self):
        code = {**claim("c", "defer", start="0:11:00"), "category": "code"}
        code["cite"] = {"source": "code", "source_id": "https://github.com/o/r@abc", "line": "src/a.jai:7"}
        keys = {**KEYS, "https://github.com/o/r@abc": "o/r"}
        both = GOOD.replace("0:10:00]", "0:10:00] [@o/r, src/a.jai:7]")
        dropped = GOOD.replace("b vague", "c duplicate")
        model = FakeModel([dropped, both])
        with tempfile.TemporaryDirectory() as d:
            write_spec.run([claim("a", "defer"), code], keys, SECTIONS, model, {}, Path(d), where=WHERE)
        self.assertIn("claim c is code and is never a `duplicate`: add [@o/r, src/a.jai:7] to the citation group", model.calls[1])
        self.assertEqual(len(model.calls), 2)


class FolderTests(unittest.TestCase):
    def test_a_section_is_written_into_the_folder_of_its_group(self):
        folders = write_spec.folders()

        self.assertEqual((folders["defer"], folders["pointers"], folders["arrays"]), ("statements", "types", "types"))


class PromptTests(unittest.TestCase):
    def test_claims_carry_their_citation_date_and_code_newest_first(self):
        old = claim("a", "defer", start="0:00:05", date="2015-01-01")
        new = {**claim("b", "defer", start="1:02:03", date="2020-01-01"), "code": "defer x;\ny;"}
        write_spec.attach_keys([old, new], KEYS)
        text = write_spec.format_claims(SECTIONS[0], [old, new])
        self.assertLess(text.index("id: b"), text.index("id: a"))
        self.assertIn("cite: [@jblow-talk-2019-05-01-language-design, 1:02:03]", text)
        self.assertIn("date: 2020-01-01", text)
        self.assertIn("code:\n    defer x;\n    y;", text)

    def test_posts_cite_their_line_when_they_have_one(self):
        post = {**claim("a", "defer"), "category": "written"}
        post["cite"] = {"source": "hacker-news", "source_id": "hn:1", "date": "2015-10-08"}
        self.assertEqual(write_spec.citation_of({**post, "source_key": "hn-2015-10-08-jai-primer-10352876"}), "[@hn-2015-10-08-jai-primer-10352876]")
        post["cite"]["line"] = 9
        self.assertEqual(write_spec.citation_of({**post, "source_key": "hn-2015-10-08-jai-primer-10352876"}), "[@hn-2015-10-08-jai-primer-10352876, 9]")

    def test_stamps_are_h_mm_ss(self):
        self.assertEqual(write_spec.stamp("0:27:08"), "0:27:08")
        self.assertEqual(write_spec.stamp("27:08"), "0:27:08")
        self.assertEqual(write_spec.stamp("1:2:03"), "1:02:03")


class StateTests(unittest.TestCase):
    def test_totals_add_up_the_sections(self):
        state = {"sections": {"a": {"rules": 2, "citations": 3, "claims": 5, "used": 3, "dropped": {"vague": 1}},
                              "b": {"rules": 1, "citations": 1, "claims": 2, "used": 1, "dropped": {"vague": 1, "conflict": 1}},
                              "c": {"failed": ["x"]}},
                 "left_out": {"low": 4}}
        total = write_spec.totals(state)
        self.assertEqual((total["sections"], total["rules"], total["citations"], total["claims"], total["used"]), (2, 3, 4, 7, 4))
        self.assertEqual(total["dropped"], {"conflict": 1, "vague": 2})
        self.assertEqual(total["failed"], ["c"])

    def test_the_state_file_round_trips(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "state.json"
            self.assertEqual(write_spec.load_state(path), {"sections": {}, "left_out": {}})
            write_spec.save_state(path, {"sections": {"a": {"hash": "x"}}, "left_out": {}})
            self.assertEqual(json.loads(path.read_text(encoding="utf-8"))["sections"]["a"]["hash"], "x")


if __name__ == "__main__":
    unittest.main()


class MergeTests(unittest.TestCase):
    """The merge step runs after a draft that passes, and again only when the merge prompt changes."""

    run_once = RunTests.run_once

    def test_a_draft_is_merged_once_and_the_merged_page_is_written(self):
        merged = "## Order\n\n`defer` runs at scope exit. [@jblow-talk-2019-05-01-language-design, 0:10:00]\n"
        with tempfile.TemporaryDirectory() as d:
            out = Path(d)

            class Merging(FakeModel):
                def __call__(self, system, user):
                    if system.startswith("You edit one page"):
                        self.merges = getattr(self, "merges", []) + [user]
                        return merged
                    return super().__call__(system, user)

            model = Merging([GOOD.replace("runs at", "runs when it reaches the")])
            state = self.run_once([claim("a", "defer")], model, {}, out)
            self.assertEqual(len(model.merges), 1)
            self.assertIn("scope exit.", (out / "statements" / "defer.md").read_text(encoding="utf-8"))
            self.assertTrue(state["sections"]["defer"]["merge"])
            again = Merging([])
            self.run_once([claim("a", "defer")], again, state, out)
            self.assertEqual((again.calls, getattr(again, "merges", [])), ([], []))

    def test_a_failed_merge_keeps_the_draft_and_is_retried(self):
        class Breaking(FakeModel):
            def __call__(self, system, user):
                if system.startswith("You edit one page"):
                    return "no citation\n"
                return super().__call__(system, user)

        with tempfile.TemporaryDirectory() as d:
            out = Path(d)
            state = self.run_once([claim("a", "defer")], Breaking([GOOD]), {}, out, attempts=2)
            self.assertIn("runs at scope exit", (out / "statements" / "defer.md").read_text(encoding="utf-8"))
            entry = state["sections"]["defer"]
            self.assertTrue(entry["merge_failed"])
            self.assertNotIn("merge", entry)
            retry = FakeModel([])
            state = self.run_once([claim("a", "defer")], retry, state, out)
            self.assertEqual(len(retry.merges), 1)
            self.assertTrue(state["sections"]["defer"]["merge"])
