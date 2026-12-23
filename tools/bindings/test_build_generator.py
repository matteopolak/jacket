"""How the generator is compiled and made to move; no compiler runs."""

import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
import build_generator as generator


class Build(unittest.TestCase):
    def test_the_compile_reads_the_checkouts_stdlib_where_libclang_was_staged(self):
        # The packaged jaic of a release would read the stdlib beside it, where nothing was staged, and
        # link the system's libclang.
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            staged = root / "stdlib/internal/developer-tools/clang-bindings/libclang.so"
            staged.parent.mkdir(parents=True)
            staged.write_bytes(b"not an image")
            with mock.patch.object(generator, "ROOT", root), \
                    mock.patch.object(generator.platform, "system", return_value="Linux"), \
                    mock.patch.object(generator, "run") as ran:
                generator.build(Path("/package/jaic"), root / "out")
        compile_ = ran.call_args_list[-1]

        self.assertEqual(compile_.args[0][0], Path("/package/jaic"))
        self.assertEqual(compile_.kwargs["env"]["JAIC_STDLIB"], str(root / "stdlib"))

    def test_nothing_is_linked_without_the_staged_libclang(self):
        # The compiler would look further and take the machine's, Xcode's on a Mac, however old.
        with tempfile.TemporaryDirectory() as work, \
                mock.patch.object(generator, "ROOT", Path(work)), \
                mock.patch.object(generator.platform, "system", return_value="Darwin"), \
                mock.patch.object(generator, "run") as ran:
            with self.assertRaisesRegex(SystemExit, "libclang.dylib.*LLVM_PREFIX"):
                generator.build(Path("/package/jaic"), Path(work) / "out")

        self.assertNotIn(Path("/package/jaic"), [call.args[0][0] for call in ran.call_args_list])


if __name__ == "__main__":
    unittest.main()
