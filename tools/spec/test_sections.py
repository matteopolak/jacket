import re
import tempfile
import unittest
from pathlib import Path

from spec import sections


def claim(subject, kind="semantics", confidence="high", text="A sentence.", cid="c1", key="jblow-talk-2019-05-01-language-design", date=None,
          start="0:00:10", source_id="v1", code=None):
    return {"id": cid, "kind": kind, "subject": subject, "claim": text, "confidence": confidence, "quote": "q",
            "code": code, "source_key": key,
            "cite": {"source_id": source_id, "start": start, "end": start, "date": date}}


def smap():
    def section(sid, order, subject, text=()):
        return sections.Section(sid, sid.title(), "Scope.", order, subject=tuple(re.compile(p, re.I) for p in subject),
                                text=tuple(re.compile(p, re.I) for p in text))
    return [section("macros", 8, ["macro", "#expand"]), section("procedures", 6, ["procedure", "return"],
                                                                text=["multiple values"]),
            section("defer", 12, [r"\bdefer"])]


class AssignmentTests(unittest.TestCase):
    def test_the_first_matching_section_takes_the_claim(self):
        self.assertEqual(sections.section_of(claim("return in macros"), smap()), "macros")
        self.assertEqual(sections.section_of(claim("Procedure calls"), smap()), "procedures")
        self.assertEqual(sections.section_of(claim("defer"), smap()), "defer")

    def test_a_text_pattern_is_tried_only_after_every_subject_pattern(self):
        c = claim("results", text="It can give multiple values.")
        self.assertEqual(sections.section_of(c, smap()), "procedures")
        self.assertIsNone(sections.section_of(claim("results", text="Nothing."), smap()))

    def test_module_api_low_confidence_and_repeats_are_left_out(self):
        claims = [
            claim("defer", cid="a"),
            claim("Hash_Table", kind="module_api", cid="b"),
            claim("defer", confidence="low", cid="c", text="Another."),
            claim("defer", cid="d"),
            claim("quantum", cid="e", text="Other."),
        ]
        by_section, left_out = sections.assign(claims, smap())
        self.assertEqual([c["id"] for c in by_section["defer"]], ["a"])
        self.assertEqual({why: [c["id"] for c in rows] for why, rows in left_out.items()},
                         {"stdlib": ["b"], "low": ["c"], "duplicate": ["d"], "unassigned": ["e"]})

    def test_a_claim_about_a_library_name_is_stdlib_but_a_language_word_is_not(self):
        self.assertEqual(sections.usable(claim("array_add()")), "stdlib")
        self.assertEqual(sections.usable(claim("Apollo_Time")), "stdlib")
        self.assertIsNone(sections.usable(claim("defer")))
        self.assertIsNone(sections.usable(claim("for_expansion")))
        self.assertIsNone(sections.usable(claim("pointers")))

    def test_a_claim_taken_by_an_internal_section_is_left_out_as_implementation(self):
        internal = sections.Section("compiler", "Compiler", "Scope.", 9, True, (re.compile("backend"),))
        by_section, left_out = sections.assign([claim("LLVM backend", cid="x"), claim("defer", cid="y", text="Other.")], smap() + [internal])
        self.assertNotIn("compiler", by_section)
        self.assertEqual([c["id"] for c in left_out["implementation"]], ["x"])
        self.assertEqual([c["id"] for c in by_section["defer"]], ["y"])

    def test_every_claim_lands_in_exactly_one_place(self):
        claims = [claim(s, cid=str(i), text=f"t{i}") for i, s in enumerate(["macro", "defer", "none", "return"])]
        by_section, left_out = sections.assign(claims, smap())
        placed = [c["id"] for rows in by_section.values() for c in rows] + [c["id"] for rows in left_out.values() for c in rows]
        self.assertEqual(sorted(placed), ["0", "1", "2", "3"])

    def test_the_shipped_map_loads_with_unique_ids_and_orders(self):
        loaded = sections.load_map()
        self.assertGreaterEqual(len(loaded), 15)
        self.assertEqual([s.order for s in sections.outline(loaded)], sorted(s.order for s in loaded))

    def test_a_map_with_a_repeated_id_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "m.toml"
            row = '[[section]]\nid = "a"\ntitle = "A"\nscope = "S."\norder = {}\nsubject = ["x"]\n'
            path.write_text(row.format(1) + row.format(2), encoding="utf-8")
            with self.assertRaises(ValueError):
                sections.load_map(path)

    def test_the_shipped_map_places_the_core_subjects(self):
        loaded = sections.load_map()
        expected = {"defer": "defer", "for expansion": "for-expansion", "using": "using", "#run": "directives-run",
                    "#insert": "directives-insert", "#if": "static-if", "#import": "imports", "#modify": "modify",
                    "polymorphic procedures": "polymorphism", "push_context": "context",
                    "struct literals": "struct-initialization", "workspaces": "workspaces",
                    "build options": "build-system", "macros": "macros", "multiple return values": "returns",
                    "operator overloading": "operator-overloading", "LLVM backend": "backends",
                    "compare_and_swap": "intrinsics", "backtick": "backticks", "string literals": "lexical"}
        for subject, section in expected.items():
            self.assertEqual(sections.section_of(claim(subject), loaded), section, subject)


class HashTests(unittest.TestCase):
    def test_the_hash_ignores_claim_order(self):
        a, b = claim("defer", cid="a"), claim("defer", cid="b", text="Other.")
        self.assertEqual(sections.section_hash([a, b]), sections.section_hash([b, a]))

    def test_the_hash_changes_with_the_text_date_confidence_and_span_of_a_claim(self):
        base = claim("defer")
        before = sections.section_hash([base])
        for change in ({"claim": "Changed."}, {"confidence": "medium"}, {"code": "x := 1;"}):
            self.assertNotEqual(sections.section_hash([{**base, **change}]), before, change)
        dated = {**base, "cite": {**base["cite"], "date": "2020-01-01"}}
        moved = {**base, "cite": {**base["cite"], "start": "0:00:20", "end": "0:00:20"}}
        self.assertNotEqual(sections.section_hash([dated]), before)
        self.assertNotEqual(sections.section_hash([moved]), before)

    def test_the_hash_ignores_what_cannot_change_the_page(self):
        base = claim("defer")
        other = {**base, "quote": "another quote", "chunk": "9.0", "title": "x"}
        self.assertEqual(sections.section_hash([base]), sections.section_hash([other]))

    def test_a_new_claim_changes_the_hash(self):
        a = claim("defer", cid="a")
        self.assertNotEqual(sections.section_hash([a]), sections.section_hash([a, claim("defer", cid="b")]))


class IncrementalTests(unittest.TestCase):
    def test_only_sections_with_a_changed_claim_set_are_listed(self):
        defer = [claim("defer", cid="a")]
        macros = [claim("macro", cid="b")]
        state = {"defer": {"hash": sections.section_hash(defer)}, "macros": {"hash": "stale"}}
        by_section = {"defer": defer, "macros": macros, "procedures": [], "using": [claim("using", cid="c")]}
        self.assertEqual(sections.changed_sections(by_section, state), ["macros", "using"])

    def test_nothing_changed_means_nothing_to_write(self):
        defer = [claim("defer", cid="a")]
        self.assertEqual(sections.changed_sections({"defer": defer}, {"defer": {"hash": sections.section_hash(defer)}}), [])


if __name__ == "__main__":
    unittest.main()
