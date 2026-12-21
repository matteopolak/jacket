"""The native-libs cache key covers the sources of every library built from this repository."""
import unittest

from toolkit.repo import ROOT
from toolkit.upstream import Manifest


class CacheKey(unittest.TestCase):
    def test_every_local_folder_of_the_manifest_is_in_the_key(self):
        manifest = {"libraries": Manifest().libraries()}
        action = (ROOT / ".github/actions/native-libs-cache/action.yml").read_text(encoding="utf-8")
        key = next(line for line in action.splitlines() if line.strip().startswith('echo "key=$prefix-'))
        locals_ = {lib["local"] for lib in manifest["libraries"].values() if "local" in lib}
        self.assertTrue(locals_)
        for folder in sorted(locals_):
            covered = f"'{folder}/**'" in key or folder.startswith("tools/native_libs/")
            self.assertTrue(covered, f"{folder} is built into a library but is not in the cache key")

    def test_the_key_covers_the_manifest_that_pins_the_sources(self):
        action = (ROOT / ".github/actions/native-libs-cache/action.yml").read_text(encoding="utf-8")
        key = next(line for line in action.splitlines() if line.strip().startswith('echo "key=$prefix-'))
        self.assertIn("'tools/bindings/sources.json'", key)


if __name__ == "__main__":
    unittest.main()
