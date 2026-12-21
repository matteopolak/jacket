import io
import tarfile
import tempfile
import unittest
from pathlib import Path

import autobahn


def layer(path: Path, members: list[tuple[str, bytes | None]]) -> Path:
    """A layer tarball: `(name, content)` files, `(name, None)` folders."""
    with tarfile.open(path, "w") as tar:
        for name, content in members:
            info = tarfile.TarInfo(name)
            if content is None:
                info.type = tarfile.DIRTYPE
                info.mode = 0o755
                tar.addfile(info)
            else:
                info.size = len(content)
                info.mode = 0o644
                tar.addfile(info, io.BytesIO(content))
    return path


class Layers(unittest.TestCase):
    def test_a_later_layer_replaces_and_deletes_files(self):
        with tempfile.TemporaryDirectory() as folder:
            work = Path(folder)
            root = work / "root"
            root.mkdir()
            autobahn.unpack_layer(layer(work / "1.tar", [("etc", None), ("etc/a", b"one"), ("etc/b", b"two"), ("opt", None), ("opt/x", b"x")]), root)
            autobahn.unpack_layer(layer(work / "2.tar", [("etc/.wh.b", b""), ("etc/a", b"three"), ("opt/.wh..wh..opq", b""), ("opt/y", b"y")]), root)
            self.assertEqual((root / "etc/a").read_text(encoding="utf-8"), "three")
            self.assertFalse((root / "etc/b").exists())
            self.assertFalse((root / "opt/x").exists())
            self.assertEqual((root / "opt/y").read_text(encoding="utf-8"), "y")

    def test_a_link_to_the_host_is_replaced_not_followed(self):
        with tempfile.TemporaryDirectory() as folder:
            work = Path(folder)
            root = work / "root"
            (root / "etc").mkdir(parents=True)
            outside = work / "outside"
            outside.write_text("host", encoding="utf-8")
            (root / "etc/mtab").symlink_to(outside)
            autobahn.unpack_layer(layer(work / "1.tar", [("etc/mtab", b"image")]), root)
            self.assertEqual(outside.read_text(encoding="utf-8"), "host")
            self.assertEqual((root / "etc/mtab").read_text(encoding="utf-8"), "image")


class Results(unittest.TestCase):
    CASES = {
        "1.1.1": {"behavior": "OK", "close": "OK"},
        "2.10": {"behavior": "NON-STRICT", "close": "OK"},
        "2.9": {"behavior": "INFORMATIONAL", "close": "INFORMATIONAL"},
        "10.1.1": {"behavior": "FAILED", "close": "OK"},
    }

    def test_only_cases_that_are_not_plain_ok_are_listed_in_case_order(self):
        self.assertEqual(list(autobahn.not_ok(self.CASES)), ["2.9", "2.10", "10.1.1"])

    def test_informational_and_non_strict_pass(self):
        self.assertEqual(autobahn.summary(self.CASES), (3, 1))


if __name__ == "__main__":
    unittest.main()
