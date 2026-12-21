"""`fetch` stages the validator's test data from the pinned archive, on every host."""
import io
import os
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import fetch as fetch_module


def archive(path, names):
    """A gzip tar of one top-level folder holding `names` and their folders, laid out like a GitHub source archive."""
    with tarfile.open(path, "w:gz") as tar:
        folders = sorted({str(Path(*Path(name).parts[:i]).as_posix()) for name in names for i in range(1, len(Path(name).parts))})
        for folder in folders:
            member = tarfile.TarInfo("glTF-Validator-602c540/" + folder)
            member.type = tarfile.DIRTYPE
            member.mode = 0o755
            tar.addfile(member)
        for name in names:
            data = name.encode()
            member = tarfile.TarInfo("glTF-Validator-602c540/" + name)
            member.size = len(data)
            tar.addfile(member, io.BytesIO(data))


class FetchTests(unittest.TestCase):
    def test_extracts_the_test_data_below_the_output_folder(self):
        self.check_extraction(lambda folder: folder)

    @unittest.skipUnless(os.name == "nt", "extended-length paths exist on Windows only")
    def test_extracts_below_an_extended_length_output_folder(self):
        # `jacket test` hands its tools canonical paths like this one, where `/` is not a separator.
        self.check_extraction(lambda folder: Path("\\\\?\\" + str(folder)))

    def check_extraction(self, output_folder):
        with tempfile.TemporaryDirectory() as scratch:
            scratch = Path(scratch).resolve()
            tarball = scratch / "validator.tar.gz"
            wanted = "test/base/data/nested/model.gltf"
            archive(tarball, [wanted, "test/base/data/top.glb", "src/other.txt"])

            with mock.patch.object(fetch_module, "output_dir", lambda *parts: output_folder(scratch / "out").joinpath(*parts)), \
                    mock.patch.object(fetch_module, "archive", lambda *args, **kwargs: tarball):
                root = fetch_module.fetch()

            staged = root / "validator"
            self.assertEqual((staged / wanted).read_text(encoding="utf-8"), wanted)
            self.assertTrue((staged / "test/base/data/top.glb").is_file())
            self.assertFalse((staged / "src").exists())


if __name__ == "__main__":
    unittest.main()


