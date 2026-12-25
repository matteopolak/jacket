#!/usr/bin/env python3
"""`package_release.sh`, run with stubs for every program that would build something."""

import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

# Records what a program was run for and the oldest macOS it would build for.
STUB = '#!/bin/sh\necho "$(basename "$0") $* target=${MACOSX_DEPLOYMENT_TARGET:-unset}" >> "$STUB_LOG"\n'


@unittest.skipUnless(os.name == "posix" and shutil.which("bash"), "needs bash and shell scripts")
class MacosDeploymentTarget(unittest.TestCase):
    def package(self, name, filled=False):
        with tempfile.TemporaryDirectory() as scratch:
            top = Path(scratch)
            out, stubs, log = top / "target/pgo/dist", top / "stubs", top / "log"
            for folder in (out, stubs, top / "stdlib", top / "editors/debugger", top / "playground",
                           top / f"jacket-{name}/native-libs/{name}", top / "bindings/any/Extensions/Bindings"):
                folder.mkdir(parents=True)
            programs = [out / tool for tool in ("jaic", "jailsp", "jailint", "jacket", "libjaic_backend.dylib")]
            for program in programs + [stubs / tool for tool in ("python3", "strip", "codesign")]:
                program.write_text(STUB, encoding="utf-8")
                program.chmod(0o755)
            if filled:
                (out / "bindings/x/Extensions/Bindings").mkdir(parents=True)
                (out / "bindings/x/made_by_the_training.jai").touch()
            for file in ("README.md", "CHANGELOG.md", "LICENSE", "LICENSE-EXCEPTION",
                         "playground/jai_wasm.wasm", "playground/THIRD_PARTY_RUST.txt"):
                (top / file).touch()
            env = {k: v for k, v in os.environ.items() if k != "MACOSX_DEPLOYMENT_TARGET"}
            env.update(
                PATH=f"{stubs}{os.pathsep}{env['PATH']}", STUB_LOG=str(log), RUNNER_OS="macOS", NAME=name,
                RUNNER_TEMP=scratch, PLAYGROUND_DIR="playground", GITHUB_ENV=str(top / "env"), GITHUB_WORKSPACE=scratch,
            )
            result = subprocess.run(
                ["bash", str(ROOT / "tools/ci/package_release.sh")], cwd=top, env=env, capture_output=True, text=True, encoding="utf-8"
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue((top / f"jacket-{name}/bindings/any/Extensions/Bindings").is_dir())
            if filled:
                self.assertTrue((top / f"jacket-{name}/bindings/x/made_by_the_training.jai").is_file())
            return log.read_text(encoding="utf-8").splitlines()

    def test_everything_that_is_built_runs_on_the_oldest_macos_of_the_archive(self):
        for name, target in (("macos-arm64", "11.0"), ("macos-x64", "10.12")):
            with self.subTest(name):
                built = [line for line in self.package(name)
                         if any(what in line for what in ("package_native_libs.py", "build_generator.py", "recipe_licences.py", "jaifmt/main.jai"))]
                self.assertEqual(len(built), 4, built)
                for line in built:
                    self.assertTrue(line.endswith(f"target={target}"), line)


    def test_bindings_the_training_filled_are_packaged_and_not_filled_again(self):
        ran = self.package("macos-arm64", filled=True)
        self.assertFalse([line for line in ran if "recipe_licences.py" in line], ran)
        self.assertTrue([line for line in ran if "build_generator.py" in line], ran)


if __name__ == "__main__":
    unittest.main()
