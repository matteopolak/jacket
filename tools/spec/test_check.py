import unittest

from spec import check


def claim(cid, key, start="0:10:00", end=None, text="Defer runs at scope exit.", code=None, quote="q", line=None,
          subject="defer"):
    cite = {"source_id": "x", "start": start, "end": end or start, "date": None}
    if line:
        cite["line"] = line
    return {"id": cid, "source_key": key, "claim": text, "subject": subject, "code": code, "quote": quote, "cite": cite}


def post(cid, key, line=None, text="Defer is a statement."):
    c = claim(cid, key, text=text, line=line)
    del c["cite"]["start"], c["cite"]["end"]
    return c


CLAIMS = [
    claim("a", "jblow-streams-4", "0:10:00", "0:10:30", text="`defer` runs a statement at scope exit.",
          code="defer free(p);\nx := 1;"),
    claim("b", "jblow-talks-2", "1:00:05", quote="the quick brown fox jumps over the lazy dog today"),
    post("c", "hn-3"),
    post("d", "reddit-4", line=17),
]


def problems(body, claims=CLAIMS):
    return check.check_page(body, claims).problems


class CitationTests(unittest.TestCase):
    def test_a_cited_sentence_passes_and_is_counted(self):
        result = check.check_page("## Scope\n\nA `defer` runs at scope exit. [@jblow-streams-4, 0:10:15] [@hn-3]\n", CLAIMS)
        self.assertEqual(result.problems, [])
        self.assertEqual((result.rules, result.citations, result.cited_claims), (1, 2, {"a", "c"}))

    def test_a_time_inside_the_span_is_accepted_and_outside_is_not(self):
        self.assertEqual(problems("Runs at exit. [@jblow-streams-4, 0:10:00]\n"), [])
        self.assertEqual(problems("Runs at exit. [@jblow-streams-4, 0:10:30]\n"), [])
        self.assertTrue(problems("Runs at exit. [@jblow-streams-4, 0:10:31]\n"))
        self.assertTrue(problems("Runs at exit. [@jblow-streams-4, 0:09:59]\n"))

    def test_a_key_of_another_section_is_rejected(self):
        self.assertTrue(problems("Runs at exit. [@jblow-streams-9, 0:10:15]\n"))
        self.assertTrue(problems("Runs at exit. [@jblow-talks-2, 0:10:15]\n"))

    def test_a_post_takes_no_location_or_its_claims_line(self):
        self.assertEqual(problems("Runs at exit. [@hn-3]\n"), [])
        self.assertEqual(problems("Runs at exit. [@reddit-4, 17]\n"), [])
        self.assertEqual(problems("Runs at exit. [@reddit-4]\n"), [])
        self.assertTrue(problems("Runs at exit. [@reddit-4, 18]\n"))
        self.assertTrue(problems("Runs at exit. [@hn-3, 0:10:15]\n"))

    def test_a_video_citation_needs_a_time(self):
        self.assertTrue(problems("Runs at exit. [@jblow-streams-4]\n"))

    def test_zero_or_too_many_or_repeated_citations_fail(self):
        self.assertTrue(problems("Runs at exit.\n"))
        group = "[@hn-3] [@reddit-4] [@jblow-streams-4, 0:10:15] [@jblow-talks-2, 1:00:05] [@jblow-streams-4, 0:10:20]"
        self.assertEqual(problems(f"Runs at exit. {group}\n"), [])
        self.assertTrue(problems(f"Runs at exit. {group} [@reddit-4, 17] [@jblow-streams-4, 0:10:25]\n"))
        self.assertTrue(problems("Runs at exit. [@hn-3] [@hn-3]\n"))

    def test_a_paragraph_may_end_in_one_group_covering_its_sentences(self):
        result = check.check_page("First rule. Second rule. [@hn-3] [@reddit-4]\n", CLAIMS)
        self.assertEqual((result.problems, result.rules, result.citations), ([], 2, 2))
        self.assertEqual(problems("First rule. [@hn-3] Second rule. [@reddit-4]\n"), [])

    def test_a_paragraph_must_end_in_a_citation(self):
        self.assertTrue(problems("First rule. [@hn-3] Second rule.\n"))
        self.assertTrue(problems("First rule. Second rule.\n"))

    def test_list_items_are_sentences(self):
        self.assertEqual(problems("- One rule. [@hn-3]\n- Two rule. [@reddit-4, 17]\n"), [])
        self.assertTrue(problems("- One rule. [@hn-3]\n- No cite here.\n"))

    def test_headings_need_no_citation_but_a_title_is_refused(self):
        self.assertEqual(problems("## Order\n\nRuns. [@hn-3]\n"), [])
        self.assertTrue(problems("# Title\n\nRuns. [@hn-3]\n"))
        self.assertTrue(problems("## Order [@hn-3]\n\nRuns. [@hn-3]\n"))

    def test_a_page_without_a_rule_fails(self):
        self.assertTrue(problems("## Only a heading\n"))


class CodeTests(unittest.TestCase):
    def test_code_lines_must_come_from_a_claim(self):
        ok = "Frees on exit. [@jblow-streams-4, 0:10:15]\n\n```jai\ndefer free(p);\nx := 1;\n```\n"
        self.assertEqual(problems(ok), [])
        bad = "Frees on exit. [@jblow-streams-4, 0:10:15]\n\n```jai\ndefer free(q);\n```\n"
        self.assertTrue(problems(bad))

    def test_inline_code_must_appear_in_a_claim(self):
        self.assertEqual(problems("A `defer` runs. [@hn-3]\n"), [])
        self.assertTrue(problems("A `defer_all` runs. [@hn-3]\n"))

    def test_an_unclosed_block_fails(self):
        self.assertTrue(problems("Runs. [@hn-3]\n\n```jai\ndefer free(p);\n"))


class WordingTests(unittest.TestCase):
    def test_version_numbers_and_provenance_words_fail(self):
        self.assertTrue(problems("Added in 1.2.3. [@hn-3]\n"))
        self.assertTrue(problems("The speaker says it runs. [@hn-3]\n"))
        self.assertTrue(problems("The official compiler runs it. [@hn-3]\n"))

    def test_copying_seven_words_of_a_quote_fails(self):
        self.assertTrue(problems("The quick brown fox jumps over the lazy dog. [@jblow-talks-2, 1:00:05]\n"))
        self.assertEqual(problems("A fox jumps over a dog. [@jblow-talks-2, 1:00:05]\n"), [])


class OutputTests(unittest.TestCase):
    def test_the_dropped_list_follows_the_body(self):
        body, dropped = check.split_output("Runs. [@hn-3]\n=== DROPPED ===\nabc vague\n`def` conflict\nnonsense\nxyz other\n")
        self.assertEqual(body, "Runs. [@hn-3]\n")
        self.assertEqual(dropped, {"abc": "vague", "def": "conflict"})

    def test_no_dropped_marker_means_nothing_dropped(self):
        self.assertEqual(check.split_output("Runs. [@hn-3]"), ("Runs. [@hn-3]\n", {}))


if __name__ == "__main__":
    unittest.main()
