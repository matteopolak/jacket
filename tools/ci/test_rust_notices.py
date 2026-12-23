import importlib.util
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location(
    "notices", Path(__file__).with_name("rust_notices.py")
)
notices = importlib.util.module_from_spec(spec)
spec.loader.exec_module(notices)


def crate(folder, name, files, license=None):
    root = Path(folder) / name
    root.mkdir()
    for file, text in files.items():
        (root / file).write_text(text, encoding="utf-8")
    return {
        "name": name,
        "version": "1.0.0",
        "license": license,
        "manifest_path": str(root / "Cargo.toml"),
    }


class NoticeTests(unittest.TestCase):
    def test_a_shared_text_is_written_once_with_every_crate_that_uses_it(self):
        with tempfile.TemporaryDirectory() as folder:
            packages = [
                crate(folder, "a", {"LICENSE-MIT": "MIT text"}, "MIT"),
                crate(folder, "b", {"LICENSE": "MIT text\n"}, "MIT"),
                crate(folder, "c", {"LICENSE-APACHE": "Apache text"}, "Apache-2.0"),
            ]
            text = notices.render(packages)
        self.assertEqual(text.count("MIT text"), 1)
        self.assertIn("Used by: a 1.0.0, b 1.0.0", text)
        self.assertIn("Used by: c 1.0.0", text)

    def test_a_crate_without_a_license_file_is_listed_with_its_declared_license(self):
        with tempfile.TemporaryDirectory() as folder:
            packages = [crate(folder, "bare", {"README.md": "x"}, "Apache-2.0")]
            text = notices.render(packages)
            self.assertIn("bare 1.0.0: Apache-2.0", text)
            self.assertEqual(notices.undeclared(packages), [])

    def test_a_crate_with_no_license_at_all_is_reported(self):
        with tempfile.TemporaryDirectory() as folder:
            packages = [crate(folder, "none", {"README.md": "x"})]
            self.assertEqual(
                [p["name"] for p in notices.undeclared(packages)], ["none"]
            )

    def test_only_normal_dependencies_of_the_shipped_tools_count(self):
        metadata = {
            "packages": [
                {"id": "t", "name": "jaic", "version": "1", "source": None},
                {"id": "n", "name": "normal", "version": "1", "source": "registry+x"},
                {"id": "b", "name": "build", "version": "1", "source": "registry+x"},
                {"id": "o", "name": "other_tool", "version": "1", "source": None},
            ],
            "resolve": {
                "nodes": [
                    {
                        "id": "t",
                        "deps": [
                            {"pkg": "n", "dep_kinds": [{"kind": None}]},
                            {"pkg": "b", "dep_kinds": [{"kind": "build"}]},
                        ],
                    },
                    {"id": "n", "deps": []},
                    {"id": "b", "deps": []},
                    {"id": "o", "deps": []},
                ]
            },
        }
        self.assertEqual(
            [p["name"] for p in notices.shipped_crates(metadata)], ["normal"]
        )


class StandardLibraryTests(unittest.TestCase):
    def test_the_standard_library_is_listed_with_the_toolchains_texts(self):
        with tempfile.TemporaryDirectory() as folder:
            texts = Path(folder) / "share/doc/rust/licenses"
            texts.mkdir(parents=True)
            (texts / "Apache-2.0.txt").write_text("Apache text", encoding="utf-8")
            (texts / "Unicode-3.0.txt").write_text("Unicode text", encoding="utf-8")
            said = notices.render([], standard=notices.standard_library(Path(folder), "1.2.3"))
        self.assertIn("Rust standard library 1.2.3", said)
        self.assertIn("Apache text", said)
        self.assertIn("Unicode text", said)

    def test_a_toolchain_without_the_texts_is_an_error(self):
        with tempfile.TemporaryDirectory() as folder:
            with self.assertRaisesRegex(SystemExit, "rustup"):
                notices.standard_library(Path(folder), "1.2.3")


if __name__ == "__main__":
    unittest.main()
