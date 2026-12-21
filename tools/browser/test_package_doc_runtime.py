"""Check that the `jacket doc` playground archive holds the right files and packs the same bytes every time."""

import json
from pathlib import Path
import tarfile
import tempfile
import unittest
import package_doc_runtime as pack
from toolkit.hashing import sha256_file


def stage(root, examples=()):
    for name in pack.REQUIRED:
        (root / name).write_text("{}")
    (root / "examples.json").write_text(json.dumps({"examples": list(examples)}))
    (root / "extra.mjs").write_text("not listed")


class PackageDocRuntimeTests(unittest.TestCase):
    def test_archive_holds_required_files_and_listed_examples_only(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            bundle = root / "bundle"
            (bundle / "hello" / "assets").mkdir(parents=True)
            stage(bundle, [{"name": "hello", "files": ["main.jai"], "assets": ["assets/a.png"]}])
            (bundle / "hello" / "main.jai").write_text("main :: () {}")
            (bundle / "hello" / "assets" / "a.png").write_bytes(b"png")
            archive = pack.pack(bundle, "1.2.3", root / "out")
            self.assertEqual(archive.name, "jacket-playground-1.2.3.tar.gz")
            with tarfile.open(archive) as tar:
                self.assertEqual(
                    tar.getnames(),
                    ["engine.mjs", "examples.json", "hello/assets/a.png", "hello/main.jai", "jai_wasm.wasm", "jaifmt-playground.jai"],
                )

    def test_same_bundle_packs_to_same_bytes(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            stage(root)
            first = sha256_file(pack.pack(root, "1.2.3", root / "a"))
            second = sha256_file(pack.pack(root, "1.2.3", root / "b"))
            self.assertEqual(first, second)

    def test_missing_and_unsafe_files_are_refused(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            stage(root, [{"name": "x", "files": ["../secret"], "assets": []}])
            with self.assertRaisesRegex(SystemExit, "unsafe"):
                pack.pack(root, "1.2.3", root / "out")
            (root / "engine.mjs").unlink()
            with self.assertRaisesRegex(SystemExit, "no engine.mjs"):
                pack.pack(root, "1.2.3", root / "out")

    def test_version_must_be_a_version(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            stage(root)
            with self.assertRaises(SystemExit):
                pack.pack(root, "../1", root / "out")


if __name__ == "__main__":
    unittest.main()
