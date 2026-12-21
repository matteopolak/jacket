import json
import re
import tempfile
import unittest
from pathlib import Path

from toolkit import upstream

SAMPLE = {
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
            "license": ["LICENSE"],
            "latest": {"git": "file:///tiny.git", "tag": r"^release-\d+\.\d+\.\d+$"},
        },
        "held": {"repository": "example/held", "revision": "7", "latest": None, "why": "held: for a reason"},
    },
    "libraries": {"tiny": {"source": "tiny", "units": ["tiny.c"]}},
    "host": {"macos_sdk": {"minimum_version": "27.2"}},
}


class Reader(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name) / "sources.json"
        self.path.write_text(json.dumps(SAMPLE), encoding="utf-8")
        self.manifest = upstream.Manifest(self.path)

    def test_the_pin_spells_out_the_archive_and_leaves_the_release_lookup_out(self):
        pin = self.manifest.pin("tiny")
        self.assertEqual(pin["archive"]["url"], "https://example.test/tiny/release-1.2.0/tiny-1.2.0.tar.gz")
        self.assertEqual(pin["archive"]["root"], "tiny-1.2.0")
        self.assertEqual(pin["license"], ["LICENSE"])
        for key in upstream.RELEASE_FIELDS:
            self.assertNotIn(key, pin)

    def test_the_entry_is_as_written(self):
        self.assertEqual(self.manifest.entry("tiny")["archive"]["url"], SAMPLE["sources"]["tiny"]["archive"]["url"])

    def test_the_version_is_the_revision_without_a_pattern(self):
        self.assertEqual(upstream.version_of({"revision": "6.2"}), "6.2")

    def test_a_revision_the_version_pattern_does_not_match_is_an_error(self):
        with self.assertRaises(ValueError):
            upstream.version_of({"revision": "v1", "version": "^release-(.+)$"})

    def test_build_has_the_sources_as_pins_and_the_libraries(self):
        built = self.manifest.build()
        self.assertEqual(built["sources"]["tiny"], self.manifest.pin("tiny"))
        self.assertEqual(built["libraries"], SAMPLE["libraries"])

    def test_a_file_without_libraries_has_none(self):
        self.path.write_text(json.dumps({"sources": {}}), encoding="utf-8")
        self.assertEqual(upstream.load(self.path), {"sources": {}, "libraries": {}})

    def test_an_unknown_source_names_the_file(self):
        with self.assertRaisesRegex(KeyError, "nothing: no such source in sources.json"):
            self.manifest.pin("nothing")

    def test_host_sources_are_read_as_written(self):
        self.assertEqual(self.manifest.host("macos_sdk")["minimum_version"], "27.2")


HEX = re.compile(r"^[0-9a-f]{64}$")


class Committed(unittest.TestCase):
    """The pins in `tools/bindings/sources.json` itself."""

    @classmethod
    def setUpClass(cls):
        cls.manifest = upstream.Manifest()

    def test_every_source_is_pinned_to_a_revision_and_says_how_to_find_a_newer_one_or_why_not(self):
        for name in self.manifest.names():
            entry = self.manifest.entry(name)
            with self.subTest(source=name):
                self.assertTrue(entry.get("repository"))
                self.assertTrue(entry.get("revision"))
                self.assertTrue(entry.get("latest") or entry.get("why"), "needs `latest` or `why`")
                self.assertFalse(entry.get("latest") and entry.get("why"), "`latest` and `why` are exclusive")

    def test_every_archive_and_file_has_a_sha256_and_no_placeholder_is_left(self):
        for name, pin in self.manifest.pins().items():
            with self.subTest(source=name):
                if "archive" in pin:
                    self.assertRegex(pin["archive"]["sha256"], HEX)
                    self.assertFalse(re.search(r"[{}]", pin["archive"]["url"] + pin["archive"].get("root", "")))
                for digest in pin.get("files", {}).values():
                    self.assertRegex(digest, HEX)

    def test_a_version_pattern_matches_its_own_revision(self):
        for name in self.manifest.names():
            entry = self.manifest.entry(name)
            if "version" in entry:
                with self.subTest(source=name):
                    upstream.version_of(entry)

    def test_every_library_names_a_pinned_source(self):
        names = set(self.manifest.names()) | {"repo"}
        for name, lib in self.manifest.libraries().items():
            used = [lib["source"]] if "source" in lib else []
            used += [prebuilt["source"] for prebuilt in lib.get("prebuilt", {}).values()]
            with self.subTest(library=name):
                self.assertTrue(used)
                self.assertLessEqual(set(used), names)

    def test_every_source_a_library_builds_names_its_licenses(self):
        for name, lib in self.manifest.libraries().items():
            for source in [lib.get("source"), *(p["source"] for p in lib.get("prebuilt", {}).values())]:
                if source and source != "repo":
                    with self.subTest(library=name, source=source):
                        self.assertTrue(self.manifest.pin(source).get("license"))

    def test_the_old_manifests_are_gone(self):
        for old in ("tools/native_libs/native-libs.json", "tools/binding_providers/dependencies.json",
                    "tools/bindings/webgpu.json"):
            with self.subTest(file=old):
                self.assertFalse((upstream.ROOT / old).exists())


if __name__ == "__main__":
    unittest.main()
