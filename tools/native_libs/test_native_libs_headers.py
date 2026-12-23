import subprocess
import unittest
from unittest import mock

import build_native_libs

MISSING = "output.c:37:10: fatal error: alsa/asoundlib.h: No such file or directory\n"


class MissingHeaderTests(unittest.TestCase):
    def compile(self, stderr, platform="linux"):
        failed = subprocess.CalledProcessError(1, ["cc"], stderr=stderr)

        with mock.patch.object(build_native_libs.subprocess, "run", side_effect=failed), \
                mock.patch.object(build_native_libs.sys, "stderr"), \
                mock.patch.object(build_native_libs.sys, "platform", platform):
            build_native_libs.compile_unit(["cc", "-c", "output.c"])

    def test_a_missing_header_names_the_command_that_installs_it(self):
        with self.assertRaisesRegex(SystemExit, "alsa/asoundlib.h.*bash tools/ci/install_ci_native_linux.sh"):
            self.compile(MISSING)

    def test_another_compile_error_stays_a_failed_command(self):
        with self.assertRaises(subprocess.CalledProcessError):
            self.compile("output.c:1:1: error: expected declaration\n")

    def test_another_system_is_not_told_to_run_the_ubuntu_script(self):
        with self.assertRaises(subprocess.CalledProcessError):
            self.compile(MISSING, platform="darwin")


if __name__ == "__main__":
    unittest.main()
