"""How the generator is compiled and made to move; no compiler runs."""

import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
import build_generator as generator


class Build(unittest.TestCase):
    def test_the_compile_reads_the_checkouts_stdlib_and_stages_no_libclang(self):
        # The packaged jaic of a release would read the stdlib beside it, where no helper was built.
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            with mock.patch.object(generator, "ROOT", root), \
                    mock.patch.object(generator.platform, "system", return_value="Linux"), \
                    mock.patch.object(generator, "run") as ran:
                generator.build(Path("/package/jaic"), root / "out")
        compile_ = ran.call_args_list[-1]

        self.assertEqual(compile_.args[0][0], Path("/package/jaic"))
        self.assertEqual(compile_.kwargs["env"]["JAIC_STDLIB"], str(root / "stdlib"))
        self.assertFalse([call for call in ran.call_args_list if "libclang" in str(call) or "bindings.py" in str(call)])


if __name__ == "__main__":
    unittest.main()
