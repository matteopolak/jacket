import hashlib
import json
import tempfile
import unittest
from pathlib import Path

from bindings import sources

PINS = {
    "format": 1,
    "sources": {
        "tiny": {
            "repository": "example/tiny",
            "revision": "release-1.2.0",
            "archive": {
                "url": "https://example.test/tiny/release-1.2.0/tiny-1.2.0.tar.gz",
                "sha256": "a" * 64,
                "root": "tiny-1.2.0",
            },
        },
        "pinned_commit": {
            "repository": "example/commit",
            "revision": "1" * 40,
            "files": {"include/commit.h": "b" * 64},
        },
    },
}

MANIFEST = {
    "format": 1,
    "sources": {
        "tiny": {
            "pin": "pins.json:sources.tiny",
            "latest": {"git": "file:///tiny.git", "tag": r"^release-\d+\.\d+\.\d+$", "version": "^release-(.+)$"},
        },
        "pinned_commit": {"pin": "pins.json:sources.pinned_commit", "latest": {"git": "file:///commit.git", "head": True}},
        "held": {"pin": "pins.json:sources.tiny", "latest": None, "why": "held for a reason"},
    },
    "host": {"macos_sdk": {"minimum_version": "27.2", "note": "The host's."}},
}

TAGS = ["release-1.2.0", "release-1.10.0", "release-1.9.9", "nightly", "release-2.0.0-rc1"]


def lookup(url, request):
    """A stand-in for `git ls-remote`: the tags of a source, or the commit of its head."""
    if request == "head":
        return ["2" * 40]
    return TAGS


class Fixture(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.root = Path(self.folder.name)
        (self.root / "pins.json").write_text(json.dumps(PINS, indent=2) + "\n")
        (self.root / "sources.json").write_text(json.dumps(MANIFEST, indent=2) + "\n")
        self.manifest = sources.Manifest(self.root / "sources.json", self.root)


class Reading(Fixture):
    def test_a_source_is_the_pin_its_entry_points_to(self):
        self.assertEqual(self.manifest.pin("tiny")["revision"], "release-1.2.0")
        self.assertEqual(self.manifest.pin("pinned_commit")["files"], {"include/commit.h": "b" * 64})

    def test_the_host_sdk_is_listed_with_its_minimum_version(self):
        self.assertEqual(self.manifest.host("macos_sdk")["minimum_version"], "27.2")

    def test_an_unknown_source_is_an_error_that_names_it(self):
        with self.assertRaisesRegex(KeyError, "nothing"):
            self.manifest.pin("nothing")

    def test_a_pin_that_is_missing_from_its_file_is_an_error(self):
        broken = json.loads((self.root / "sources.json").read_text())
        broken["sources"]["tiny"]["pin"] = "pins.json:sources.absent"
        (self.root / "sources.json").write_text(json.dumps(broken))
        with self.assertRaisesRegex(ValueError, "absent"):
            sources.Manifest(self.root / "sources.json", self.root).pin("tiny")

    def test_the_committed_manifest_has_every_source_the_generator_reads(self):
        import sys
        from toolkit.repo import ROOT

        sys.path.insert(0, str(ROOT / "tools/bindings/native"))
        import generate

        committed = sources.Manifest()
        for name in committed.names():
            self.assertTrue(committed.pin(name).get("revision"), name)
        for module, names in generate.MODULES.items():
            for name in names:
                self.assertIn(name, committed.names(), f"{module} reads {name}")


class Checking(Fixture):
    def test_the_newest_tag_is_the_highest_number_that_matches(self):
        rows = sources.check(self.manifest, lookup)
        tiny = next(row for row in rows if row.name == "tiny")
        self.assertEqual((tiny.current, tiny.latest), ("release-1.2.0", "release-1.10.0"))
        self.assertTrue(tiny.behind)

    def test_a_pinned_commit_is_behind_when_the_head_moved(self):
        rows = sources.check(self.manifest, lookup)
        commit = next(row for row in rows if row.name == "pinned_commit")
        self.assertEqual(commit.latest, "2" * 40)
        self.assertTrue(commit.behind)

    def test_a_held_source_says_why_and_is_not_behind(self):
        held = next(row for row in sources.check(self.manifest, lookup) if row.name == "held")
        self.assertFalse(held.behind)
        self.assertEqual(held.note, "held for a reason")

    def test_a_source_at_its_newest_is_not_behind(self):
        rows = sources.check(self.manifest, lambda url, request: ["release-1.2.0"] if request != "head" else ["1" * 40])
        self.assertFalse(any(row.behind for row in rows))

    def test_the_summary_lists_each_source_that_is_behind(self):
        text = sources.summary(sources.check(self.manifest, lookup))
        self.assertIn("tiny: release-1.2.0 -> release-1.10.0", text)
        self.assertIn("pinned_commit", text)
        self.assertNotIn("held", text.split("held for")[0] if "held for" in text else text)


class Updating(Fixture):
    def download(self, url):
        return b"archive of " + url.encode()

    def test_an_update_rewrites_the_revision_url_root_and_hash_in_the_pin_file(self):
        row = next(row for row in sources.check(self.manifest, lookup) if row.name == "tiny")
        sources.update_pin(self.manifest, row, self.download)
        text = (self.root / "pins.json").read_text()
        digest = hashlib.sha256(self.download("https://example.test/tiny/release-1.10.0/tiny-1.10.0.tar.gz")).hexdigest()
        pin = json.loads(text)["sources"]["tiny"]
        self.assertEqual(pin["revision"], "release-1.10.0")
        self.assertEqual(pin["archive"]["url"], "https://example.test/tiny/release-1.10.0/tiny-1.10.0.tar.gz")
        self.assertEqual(pin["archive"]["root"], "tiny-1.10.0")
        self.assertEqual(pin["archive"]["sha256"], digest)

    def test_an_update_leaves_the_other_sources_and_the_layout_of_the_file_alone(self):
        before = (self.root / "pins.json").read_text()
        row = next(row for row in sources.check(self.manifest, lookup) if row.name == "tiny")
        sources.update_pin(self.manifest, row, self.download)
        after = (self.root / "pins.json").read_text()
        self.assertEqual(json.loads(after)["sources"]["pinned_commit"], PINS["sources"]["pinned_commit"])
        self.assertEqual(len(before.splitlines()), len(after.splitlines()))

    def test_a_pin_of_files_takes_the_hash_of_each_file_at_the_new_revision(self):
        row = next(row for row in sources.check(self.manifest, lookup) if row.name == "pinned_commit")
        sources.update_pin(self.manifest, row, self.download)
        pin = json.loads((self.root / "pins.json").read_text())["sources"]["pinned_commit"]
        url = "https://raw.githubusercontent.com/example/commit/" + "2" * 40 + "/include/commit.h"
        self.assertEqual(pin["revision"], "2" * 40)
        self.assertEqual(pin["files"]["include/commit.h"], hashlib.sha256(self.download(url)).hexdigest())

    def test_a_source_that_is_not_behind_is_not_changed(self):
        row = next(row for row in sources.check(self.manifest, lookup) if row.name == "held")
        with self.assertRaises(ValueError):
            sources.update_pin(self.manifest, row, self.download)


class Reporting(unittest.TestCase):
    OLD = "A :: 1;\nB :: (x: s32) -> s32 #foreign lib;\nC :: struct {\n    x: s32;\n}\n"
    NEW = "A :: 2;\nB :: (x: s64) -> s64 #foreign lib;\nD :: 4;\nC :: struct {\n    x: s32;\n}\n"

    def test_declarations_are_found_by_name(self):
        self.assertEqual(sorted(sources.declarations(self.OLD)), ["A", "B", "C"])

    def test_added_removed_and_changed_declarations_are_listed_by_name(self):
        added, removed, changed = sources.declaration_changes(self.OLD, self.NEW)
        self.assertEqual((added, removed, changed), (["D"], [], ["A", "B"]))

    def test_the_report_names_each_source_file_and_declaration(self):
        change = sources.Change("tiny", "release-1.2.0", "release-1.10.0")
        report = sources.report(
            [change],
            {"stdlib/Tiny/declarations.jai": (self.OLD, self.NEW)},
            {"stdlib/Tiny/declarations.jai": "Tiny"},
            [("Other", "the generator stopped")],
        )
        self.assertIn("tiny: release-1.2.0 -> release-1.10.0", report)
        self.assertIn("stdlib/Tiny/declarations.jai", report)
        self.assertIn("added D", report)
        self.assertIn("changed A, B", report)
        self.assertIn("Other: the generator stopped", report)


if __name__ == "__main__":
    unittest.main()
