import argparse
import re
import unittest
from unittest import mock
from pathlib import Path, PureWindowsPath

import measure
from toolkit.repo import ROOT


class PathTests(unittest.TestCase):
    def test_every_path_is_absolute_since_the_compiler_runs_from_a_scratch_folder(self):
        arguments = argparse.Namespace(jaic="target/release/jaic", cache="cache", out="out", protoc_path=None,
                                       protobuf_src="protobuf/src")

        measure.absolute_paths(arguments)

        for name in ("jaic", "cache", "out", "protobuf_src"):
            self.assertEqual(Path(getattr(arguments, name)), Path.cwd() / getattr(arguments, name), name)
            self.assertTrue(Path(getattr(arguments, name)).is_absolute(), name)
        self.assertIsNone(arguments.protoc_path)

    def test_a_windows_path_is_written_with_forward_slashes_since_a_backslash_starts_an_escape(self):
        self.assertEqual(measure.jai_string(PureWindowsPath(r"D:\a\jacket\corpus")), '"D:/a/jacket/corpus"')


class ProgramTests(unittest.TestCase):
    def test_every_protobuf_procedure_the_program_calls_is_declared_by_the_module(self):
        module = "\n".join(p.read_text(encoding="utf-8") for p in (ROOT / "stdlib/Extensions/Protobuf").glob("*.jai"))

        for name in set(re.findall(r"Proto\.(\w+)\(", measure.PROGRAM)):
            self.assertRegex(module, rf"(?m)^{name} :: ", name)


class ExecutableTests(unittest.TestCase):
    def test_the_built_program_is_looked_for_under_the_name_the_host_gives_it(self):
        for host, name in (("windows", "prog.exe"), ("linux", "prog")):
            with mock.patch("toolkit.host.host_os", return_value=host):
                self.assertEqual(measure.executable(Path("work")), Path("work") / name, host)


if __name__ == "__main__":
    unittest.main()
