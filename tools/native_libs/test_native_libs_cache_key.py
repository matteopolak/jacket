"""A library's key covers everything it is built from, and the CI cache is keyed on those keys."""
import json
import shutil
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from native_libs import build_native_libs as builder
from toolkit.repo import ROOT

LIBRARIES = {
    "zlib": {"source": "zlib", "units": ["zlib.c"]},
    "rpmalloc": {"source": "rpmalloc", "builder": "rpmalloc"},
    "SDL3": {"source": "sdl3", "builder": "sdl3"},
}
MANIFEST = {"sources": {"zlib": {"revision": "1"}, "rpmalloc": {"revision": "1"}, "sdl3": {"revision": "1"}},
            "libraries": LIBRARIES}


class Inputs(unittest.TestCase):
    """Each input is changed in a copy of the repository; only the libraries built from it get another key."""

    @classmethod
    def setUpClass(cls):
        temp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(temp.cleanup)
        cls.root = Path(temp.name)
        ignore = shutil.ignore_patterns("__pycache__", "node_modules")
        shutil.copytree(ROOT / "tools", cls.root / "tools", ignore=ignore)
        for folder in ("stdlib/internal/bindings", "stdlib/Extensions/SDL3", "stdlib/Bindings_Generator"):
            shutil.copytree(ROOT / folder, cls.root / folder, ignore=ignore)

    def setUp(self):
        self.compiler = "cc 1.0"
        for patch in (mock.patch.object(builder, "ROOT", self.root),
                      mock.patch.object(builder, "TOOLS", self.root / "tools"),
                      mock.patch.object(builder, "compiler_version", lambda command: f"{command}: {self.compiler}")):
            patch.start()
            self.addCleanup(patch.stop)

    def keys(self):
        return {name: builder.library_key(name, MANIFEST, "linux-x64") for name in LIBRARIES}

    def changed_by(self, path):
        before = self.keys()
        file = self.root / path
        original = file.read_bytes()
        file.write_bytes(original + b"\n# changed\n")
        try:
            after = self.keys()
        finally:
            file.write_bytes(original)
        return {name for name in LIBRARIES if before[name] != after[name]}

    def test_a_module_the_build_script_imports_rebuilds_every_library(self):
        for path in ("tools/native_libs/build_native_libs.py", "tools/toolkit/download.py", "tools/toolkit/host.py",
                     "tools/toolkit/platforms.py", "tools/toolkit/upstream.py", "tools/repo_output.py"):
            with self.subTest(path=path):
                self.assertEqual(self.changed_by(path), set(LIBRARIES))

    def test_an_input_of_one_builder_rebuilds_only_its_library(self):
        inputs = {
            "rpmalloc": ["tools/binding_providers/build_rpmalloc.py", "tools/binding_providers/prepare_rpmalloc.py",
                         "tools/binding_providers/config.py", "tools/binding_providers/rpmalloc_profiles.py",
                         "tools/binding_providers/ci-rpmalloc-profiles.json",
                         "stdlib/internal/bindings/rpmalloc-heaps/sdk-domains.patch",
                         "stdlib/internal/bindings/rpmalloc-callbacks/bridge.c",
                         "stdlib/internal/bindings/rpmalloc-sdk/provenance.json"],
            "SDL3": ["tools/bindings/sdl3_native.py", "tools/bindings/sdl3_layout.py", "tools/bindings/sdl3_notices.py",
                     "tools/native_libs/sdl3/CMakeLists.txt", "tools/native_libs/sdl3/macros.c",
                     "stdlib/Extensions/SDL3/declarations.jai", "stdlib/Bindings_Generator/compatibility-names.jai"],
        }
        for library, paths in inputs.items():
            for path in paths:
                with self.subTest(path=path):
                    self.assertEqual(self.changed_by(path), {library})

    def test_a_module_one_library_imports_is_in_its_key(self):
        self.assertIn("binding_providers/prepare_rpmalloc.py", builder.script_hashes("rpmalloc2", None))
        self.assertNotIn("binding_providers/prepare_rpmalloc.py", builder.script_hashes("zlib", None))

    def test_another_compiler_rebuilds(self):
        before = self.keys()
        self.compiler = "cc 2.0"
        self.assertTrue(all(before[name] != after for name, after in self.keys().items()))


class ActionKey(unittest.TestCase):
    def test_the_ci_cache_key_follows_every_library_key(self):
        with mock.patch.object(builder, "compiler_version", return_value="cc 1.0"), \
                mock.patch.object(builder, "load_manifest", return_value=MANIFEST):
            before = builder.cache_key("linux-x64")
            changed = json.loads(json.dumps(MANIFEST))
            changed["sources"]["zlib"]["revision"] = "2"
            with mock.patch.object(builder, "load_manifest", return_value=changed):
                self.assertNotEqual(builder.cache_key("linux-x64"), before)

    def test_the_action_restores_an_older_entry_and_drops_what_is_stale_in_it(self):
        action = (ROOT / ".github/actions/native-libs-cache/action.yml").read_text(encoding="utf-8")
        self.assertIn("build_native_libs.py --print-cache-key", action)
        self.assertEqual(action.count("restore-keys: ${{ steps.key.outputs.prefix }}-"), 2)
        self.assertIn("build_native_libs.py --prune", action)


if __name__ == "__main__":
    unittest.main()
