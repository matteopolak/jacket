"""The steps of the generator's build on Windows, with no compiler run."""

import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bindings import build_generator


class Windows(unittest.TestCase):
    def test_it_needs_only_what_package_bindings_helpers_makes(self):
        """The helpers are a static library, which the generator links, and `libgenerator_platform.dll`, which
        only `jaic -interp` loads; nothing is copied beside the program."""
        with tempfile.TemporaryDirectory() as folder:
            libraries, out = Path(folder, "native"), Path(folder, "out")
            libraries.mkdir()
            for name in ("generator_platform.lib", "libgenerator_platform.dll", "libgenerator_platform.lib"):
                (libraries / name).write_bytes(b"x")
            ran = []
            with (mock.patch.object(build_generator.platform, "system", return_value="Windows"),
                  mock.patch.object(build_generator, "native_libs", return_value=libraries),
                  mock.patch.object(build_generator, "run", side_effect=lambda command, **_: ran.append(command)),
                  mock.patch.dict(build_generator.os.environ, {"LLVM_PREFIX": folder})):
                build_generator.build(Path(folder, "jaic"), out)
            self.assertEqual(len(ran), 2)
            self.assertEqual(list(out.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
