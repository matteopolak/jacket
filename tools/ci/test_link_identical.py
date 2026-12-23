import importlib.util
from pathlib import Path
import tarfile
import tempfile
import unittest

spec = importlib.util.spec_from_file_location(
    "link_identical", Path(__file__).with_name("link_identical.py")
)
link_identical = importlib.util.module_from_spec(spec)
spec.loader.exec_module(link_identical)


class LinkIdenticalTests(unittest.TestCase):
    def test_identical_files_become_one_file_that_a_tar_stores_once(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / "bindings"
            for system in ("ios-arm64", "macos-arm64", "macos-x64"):
                (root / system).mkdir(parents=True)
                (root / system / "declarations.jai").write_bytes(b"shared " * 100)
                (root / system / "own.jai").write_bytes(system.encode())

            self.assertEqual(link_identical.link(root), 2)
            self.assertEqual(link_identical.link(root), 0)

            shared = [root / s / "declarations.jai" for s in ("ios-arm64", "macos-arm64", "macos-x64")]
            self.assertEqual(len({path.stat().st_ino for path in shared}), 1)
            self.assertEqual(shared[2].read_bytes(), b"shared " * 100)
            self.assertEqual((root / "macos-x64" / "own.jai").read_bytes(), b"macos-x64")

            with tarfile.open(Path(folder) / "a.tar", "w") as tar:
                tar.add(root, arcname="bindings")
            with tarfile.open(Path(folder) / "a.tar") as tar:
                stored = [m for m in tar.getmembers() if m.name.endswith("declarations.jai")]
            self.assertEqual(sorted(m.islnk() for m in stored), [False, True, True])


if __name__ == "__main__":
    unittest.main()
