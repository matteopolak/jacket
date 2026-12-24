"""The comparison of Metal's files across release archives, on small made ones."""

import io
import sys
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from ci import check_metal_same as check
from ci import release_smoke

FILES = [f"bindings/{target}/{check.FOLDER}/{name}"
         for target in release_smoke.METAL_TARGETS for name in release_smoke.METAL_FILES]


def tar(path: Path, content) -> Path:
    """An archive of every file, the later ones with the same content as hard links, as a release's."""
    with tarfile.open(path, "w:gz") as opened:
        first = {}
        for name in FILES:
            data = content(name)
            info = tarfile.TarInfo(f"jacket-x/{name}")
            if data in first:
                info.type, info.linkname = tarfile.LNKTYPE, first[data]
                opened.addfile(info)
            else:
                first[data], info.size = info.name, len(data)
                opened.addfile(info, io.BytesIO(data))
    return path


def zipped(path: Path, content, skip: str = "") -> Path:
    with zipfile.ZipFile(path, "w") as opened:
        for name in FILES:
            if name != skip:
                opened.writestr(f"jacket-x/{name}", content(name))
    return path


def plain(name: str) -> bytes:
    return Path(name).name.encode()


class Same(unittest.TestCase):
    def test_equal_files_in_both_kinds_of_archive_pass(self):
        with tempfile.TemporaryDirectory() as folder:
            archives = [tar(Path(folder, "a.tar.gz"), plain), zipped(Path(folder, "b.zip"), plain)]
            self.assertEqual(check.differences(archives), [])

    def test_a_different_or_missing_file_is_named(self):
        def changed(name: str) -> bytes:
            return b"other" if "ios-arm64" in name and name.endswith("module.jai") else plain(name)

        with tempfile.TemporaryDirectory() as folder:
            archives = [tar(Path(folder, "a.tar.gz"), plain), zipped(Path(folder, "b.zip"), changed, skip=FILES[0])]
            found = check.differences(archives)
        self.assertEqual(len(found), 2)
        self.assertEqual(found[0], f"b.zip lacks {FILES[0]}")
        self.assertTrue(found[1].startswith("module.jai differs: "), found[1])
        self.assertIn("b.zip: bindings/ios-arm64/", found[1])


if __name__ == "__main__":
    unittest.main()
