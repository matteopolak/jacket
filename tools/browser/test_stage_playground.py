"""Check that the release archive's playground folder holds the files `jacket doc` reads, and nothing else."""

import json
from pathlib import Path
import tempfile
import unittest
import stage_playground as staging


def make(root, examples=()):
    for name in staging.REQUIRED:
        (root / name).write_text("{}", encoding="utf-8")
    (root / "examples.json").write_text(json.dumps({"examples": list(examples)}), encoding="utf-8")
    (root / "webgpu_host.mjs").write_text("not read by jacket doc", encoding="utf-8")


class StagePlaygroundTests(unittest.TestCase):
    def test_holds_required_files_and_listed_examples_only(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            bundle = root / "bundle"
            (bundle / "hello" / "assets").mkdir(parents=True)
            make(bundle, [{"name": "hello", "files": ["main.jai"], "assets": ["assets/a.png"]}])
            (bundle / "hello" / "main.jai").write_text("main :: () {}", encoding="utf-8")
            (bundle / "hello" / "assets" / "a.png").write_bytes(b"png")
            staging.stage(bundle, root / "out")
            found = sorted(p.relative_to(root / "out").as_posix() for p in (root / "out").rglob("*") if p.is_file())
            self.assertEqual(
                found,
                ["THIRD_PARTY_RUST.txt", "engine.mjs", "examples.json", "hello/assets/a.png", "hello/main.jai", "jai_wasm.wasm", "jaifmt-playground.jai"],
            )

    def test_missing_and_unsafe_files_are_refused(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            make(root, [{"name": "x", "files": ["../secret"], "assets": []}])
            with self.assertRaisesRegex(SystemExit, "unsafe"):
                staging.stage(root, root / "out")
            (root / "engine.mjs").unlink()
            with self.assertRaisesRegex(SystemExit, "no engine.mjs"):
                staging.stage(root, root / "out")


if __name__ == "__main__":
    unittest.main()
