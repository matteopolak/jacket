import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from bindings import sources
from toolkit.upstream import Manifest

MANIFEST = {
    "format": 2,
    "sources": {
        "tiny": {
            "repository": "example/tiny",
            "revision": "release-1.2.0",
            "version": "^release-(.+)$",
            "archive": {
                "url": "https://example.test/tiny/{revision}/tiny-{version}.tar.gz",
                "sha256": "a" * 64,
                "root": "tiny-{version}",
            },
            "files": {"include/tiny.h": "c" * 64},
            "latest": {"git": "file:///tiny.git", "tag": r"^release-\d+\.\d+\.\d+$"},
        },
        "pinned_commit": {
            "repository": "example/commit",
            "revision": "1" * 40,
            "files": {"include/commit.h": "b" * 64},
            "latest": {"git": "file:///commit.git", "head": True},
        },
        "held": {"repository": "example/held", "revision": "release-1.2.0", "latest": None, "why": "held for a reason"},
    },
    "libraries": {"tiny": {"source": "tiny", "units": ["tiny.c"]}},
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
        (self.root / "sources.json").write_text(json.dumps(MANIFEST, indent=2) + "\n", encoding="utf-8")
        self.manifest = Manifest(self.root / "sources.json")


class Reading(Fixture):
    def test_a_source_is_its_entry_with_the_archive_spelled_out(self):
        pin = self.manifest.pin("tiny")
        self.assertEqual(pin["revision"], "release-1.2.0")
        self.assertEqual(pin["archive"]["url"], "https://example.test/tiny/release-1.2.0/tiny-1.2.0.tar.gz")
        self.assertEqual(self.manifest.pin("pinned_commit")["files"], {"include/commit.h": "b" * 64})

    def test_the_host_sdk_is_listed_with_its_minimum_version(self):
        self.assertEqual(self.manifest.host("macos_sdk")["minimum_version"], "27.2")

    def test_an_unknown_source_is_an_error_that_names_it(self):
        with self.assertRaisesRegex(KeyError, "nothing"):
            self.manifest.pin("nothing")

    def test_the_committed_manifest_has_every_source_the_generator_reads(self):
        import sys
        from toolkit.repo import ROOT

        sys.path.insert(0, str(ROOT / "tools/bindings/generator"))
        import generate

        committed = Manifest()
        for name in committed.names():
            self.assertTrue(committed.pin(name).get("revision"), name)
        # A module also reads the headers of a library of this repository, or C code it builds elsewhere.
        known = set(committed.names()) | set(committed.libraries()) | set(committed.data.get("repo_headers", {}))
        for module, names in generate.MODULES.items():
            for name in names:
                self.assertIn(name, known, f"{module} reads {name}")

    def test_every_source_is_regenerated_by_modules_the_generator_accepts(self):
        import sys
        from toolkit.repo import ROOT

        sys.path.insert(0, str(ROOT / "tools/bindings/generator"))
        import generate

        accepted = set(generate.MODULES) - generate.GL_PARTS
        for name in Manifest().names():
            for module in sources.modules_reading(name):
                self.assertIn(module, accepted, f"{name} is read by {module}")
        self.assertIn("GL", sources.modules_reading("x11"))
        self.assertNotIn("GL_GLX", sources.modules_reading("x11"))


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

    def tiny_row(self):
        return next(row for row in sources.check(self.manifest, lookup) if row.name == "tiny")

    def written(self, name):
        return json.loads((self.root / "sources.json").read_text(encoding="utf-8"))["sources"][name]

    def test_an_update_moves_the_revision_and_hash_and_the_address_follows(self):
        sources.update_pin(self.manifest, self.tiny_row(), self.archive)
        entry = self.written("tiny")
        self.assertEqual(entry["revision"], "release-1.10.0")
        self.assertEqual(entry["archive"]["url"], MANIFEST["sources"]["tiny"]["archive"]["url"])
        digest = hashlib.sha256(self.archive("")).hexdigest()
        self.assertEqual(entry["archive"]["sha256"], digest)
        self.assertEqual(Manifest(self.root / "sources.json").pin("tiny")["archive"]["root"], "tiny-1.10.0")

    def test_the_files_of_an_archive_are_hashed_from_the_archive(self):
        import io
        import tarfile

        def download(url):
            buffer = io.BytesIO()
            with tarfile.open(fileobj=buffer, mode="w:gz") as archive:
                content = b"header of " + url.encode()
                member = tarfile.TarInfo("tiny-1.10.0/include/tiny.h")
                member.size = len(content)
                archive.addfile(member, io.BytesIO(content))
            return buffer.getvalue()

        sources.update_pin(self.manifest, self.tiny_row(), download)
        url = "https://example.test/tiny/release-1.10.0/tiny-1.10.0.tar.gz"
        self.assertEqual(self.written("tiny")["files"]["include/tiny.h"],
                         hashlib.sha256(b"header of " + url.encode()).hexdigest())

    def test_an_update_leaves_the_other_entries_and_the_layout_of_the_file_alone(self):
        before = (self.root / "sources.json").read_text(encoding="utf-8")
        sources.update_pin(self.manifest, self.tiny_row(), lambda url: self.archive(url))
        after = (self.root / "sources.json").read_text(encoding="utf-8")
        self.assertEqual(self.written("pinned_commit"), MANIFEST["sources"]["pinned_commit"])
        self.assertEqual(json.loads(after)["libraries"], MANIFEST["libraries"])
        self.assertEqual(len(before.splitlines()), len(after.splitlines()))

    def archive(self, url):
        import io
        import tarfile

        buffer = io.BytesIO()
        with tarfile.open(fileobj=buffer, mode="w:gz") as archive:
            member = tarfile.TarInfo("tiny-1.10.0/include/tiny.h")
            member.size = 3
            archive.addfile(member, io.BytesIO(b"abc"))
        return buffer.getvalue()

    def test_a_pin_of_files_takes_the_hash_of_each_file_at_the_new_revision(self):
        row = next(row for row in sources.check(self.manifest, lookup) if row.name == "pinned_commit")
        sources.update_pin(self.manifest, row, self.download)
        entry = self.written("pinned_commit")
        url = "https://raw.githubusercontent.com/example/commit/" + "2" * 40 + "/include/commit.h"
        self.assertEqual(entry["revision"], "2" * 40)
        self.assertEqual(entry["files"]["include/commit.h"], hashlib.sha256(self.download(url)).hexdigest())

    def test_a_source_that_is_not_behind_is_not_changed(self):
        row = next(row for row in sources.check(self.manifest, lookup) if row.name == "held")
        with self.assertRaises(ValueError):
            sources.update_pin(self.manifest, row, self.download)

    def test_an_archive_address_that_does_not_name_the_revision_is_refused(self):
        entry = self.manifest.data["sources"]["tiny"]
        entry["archive"]["url"] = "https://example.test/tiny/latest.tar.gz"
        (self.root / "sources.json").write_text(json.dumps(self.manifest.data), encoding="utf-8")
        manifest = Manifest(self.root / "sources.json")
        row = next(row for row in sources.check(manifest, lookup) if row.name == "tiny")
        with self.assertRaisesRegex(ValueError, "template"):
            sources.update_pin(manifest, row, self.archive)


class Fetching(Fixture):
    def test_a_package_without_a_root_is_downloaded_whole_where_the_generator_reads_it(self):
        data = json.loads((self.root / "sources.json").read_text(encoding="utf-8"))
        data["sources"]["tiny"]["archive"].pop("root")
        (self.root / "sources.json").write_text(json.dumps(data), encoding="utf-8")
        manifest = Manifest(self.root / "sources.json")

        with mock.patch("toolkit.download.pinned", return_value=Path("/cache/package")) as pinned:
            self.assertEqual(sources.fetch_source(manifest, "tiny"), "/cache/package")

        pinned.assert_called_once_with("https://example.test/tiny/release-1.2.0/tiny-1.2.0.tar.gz", "a" * 64, "pinned/" + "a" * 64)


class Generating(unittest.TestCase):
    def test_the_generator_tools_are_built_before_any_module_is_generated(self):
        calls = []
        done = mock.Mock(returncode=0, stdout="", stderr="")
        with mock.patch.object(sources, "build_generator_tools", lambda: calls.append("tools")), \
                mock.patch.object(sources.subprocess, "run", lambda *a, **k: calls.append("module") or done):
            self.assertEqual(sources.generate_modules(["A", "B"]), [])
        self.assertEqual(calls, ["tools", "module", "module"])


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
