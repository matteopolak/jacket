"""install.sh against stub toolchains in archives laid out like a release's, served through JAI_BASE_URL=file://.

Runs on macOS and Linux, with or without a published release. The release-dependent checks (a real
download, a pipe install, the installed tools) stay in the `install-sh` job of ci.yml.
"""

import json
import os
import platform
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path


import check_glibc_floor
from toolkit.repo import ROOT
from toolkit.hashing import sha256_bytes

VECTORS = json.loads((ROOT / "tests" / "installers" / "vectors.json").read_text(encoding="utf-8"))

PLATFORMS = {
    ("Darwin", "arm64"): "macos-arm64",
    ("Darwin", "x86_64"): "macos-x64",
    ("Linux", "x86_64"): "linux-x64",
    ("Linux", "aarch64"): "linux-arm64",
    ("Linux", "arm64"): "linux-arm64",
}
PLATFORM = PLATFORMS.get((platform.system(), platform.machine()))
TOOLS = ("jaic", "jailsp", "jailint", "jaifmt", "jacket")
BACKEND = "libjaic_backend.dylib" if platform.system() == "Darwin" else "libjaic_backend.so"


@unittest.skipIf(PLATFORM is None, "install.sh has no build for this platform")
class InstallSh(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(lambda: subprocess.run(["rm", "-rf", str(self.tmp)]))
        self.release = self.tmp / "release"
        self.share = self.tmp / "share"
        self.bin = self.tmp / "bin"
        self.build("9.0.1")
        self.build("9.0.2")

    def build(self, version, jaic=None):
        stage = self.tmp / f"stage-{version}" / f"jacket-{PLATFORM}"
        (stage / "stdlib" / "prelude").mkdir(parents=True)
        (stage / "stdlib" / "prelude" / "module.jai").touch()
        for tool in TOOLS:
            script = stage / tool
            text = f'#!/bin/sh\necho "{tool} {version}"\n'
            script.write_text(jaic if jaic and tool == "jaic" else text, encoding="utf-8")
            script.chmod(0o755)
        # The code generation library jaic opens from beside its real file.
        (stage / BACKEND).write_text("library\n", encoding="utf-8")
        directory = self.release / f"v{version}"
        directory.mkdir(parents=True)
        archive = directory / f"jacket-{PLATFORM}.tar.gz"
        with tarfile.open(archive, "w:gz") as tar:
            tar.add(stage, arcname=f"jacket-{PLATFORM}")
        digest = sha256_bytes(archive.read_bytes())
        (directory / "SHA256SUMS").write_text(f"{digest}  {archive.name}\n", encoding="utf-8")

    def install(self, version=None, bin_dir=None, expect_ok=True, share=None, cwd=None):
        env = {
            k: v for k, v in os.environ.items() if not k.startswith(("JAI_", "JAIC_"))
        }
        env.update(
            JAI_BASE_URL=f"file://{self.release}",
            JAI_INSTALL_DIR=str(share or self.share),
            JAI_BIN_DIR=str(bin_dir or self.bin),
        )
        if version:
            env["JAI_VERSION"] = version
        result = subprocess.run(
            ["sh", str(ROOT / "install.sh")], env=env, cwd=cwd, capture_output=True, text=True, encoding="utf-8"
        )
        if expect_ok:
            self.assertEqual(result.returncode, 0, result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0, result.stdout)
        return result

    def run_tool(self, tool):
        return subprocess.run(
            [str(self.bin / tool)], capture_output=True, text=True, encoding="utf-8"
        ).stdout.strip()

    def test_install_then_upgrade_replaces_the_old_version(self):
        self.install("9.0.1")
        self.assertEqual(self.run_tool("jaic"), "jaic 9.0.1")
        self.install("9.0.2")
        self.assertEqual(self.run_tool("jaifmt"), "jaifmt 9.0.2")
        self.assertTrue((self.share / "9.0.2").is_dir())
        self.assertFalse((self.share / "9.0.1").exists())
        self.assertEqual(
            os.readlink(self.bin / "jaic"), str(self.share / "9.0.2" / "jaic")
        )

    def test_the_code_generation_library_stays_beside_the_real_jaic(self):
        self.install("9.0.2")
        # `bin/jaic` is a symlink; jaic looks for the library beside the file it resolves to.
        real = (self.bin / "jaic").resolve()
        self.assertTrue((real.parent / BACKEND).is_file())

    def test_a_toolchain_that_does_not_run_leaves_the_working_one(self):
        self.install("9.0.1")
        refusal = "jaic: version `GLIBC_2.39' not found (required by jaic)"
        self.build("9.0.3", jaic=f'#!/bin/sh\necho "{refusal.replace(chr(96), chr(92) + chr(96))}" >&2\nexit 1\n')
        result = self.install("9.0.3", expect_ok=False)
        self.assertIn(refusal, result.stderr)
        self.assertIn("nothing was changed", result.stderr)
        self.assertEqual(self.run_tool("jaic"), "jaic 9.0.1")
        self.assertEqual(sorted(p.name for p in self.share.iterdir()), ["9.0.1"])
        if platform.system() == "Linux":
            machine = {"linux-x64": "x86_64", "linux-arm64": "aarch64"}[PLATFORM]
            floor = "{}.{}".format(*check_glibc_floor.FLOORS[machine])
            self.assertIn(f"glibc {floor} or newer", result.stderr)

    def test_relative_folders_give_links_that_work_from_anywhere(self):
        result = self.install("9.0.1", share="rel/share", bin_dir="rel/bin", cwd=self.tmp)
        self.assertIn(str(self.tmp / "rel/share/9.0.1"), result.stdout)
        linked = subprocess.run(
            [str(self.tmp / "rel/bin/jaic")], capture_output=True, text=True, encoding="utf-8", cwd="/"
        )
        self.assertEqual(linked.stdout.strip(), "jaic 9.0.1")

    def test_a_damaged_download_is_refused(self):
        archive = self.release / "v9.0.2" / f"jacket-{PLATFORM}.tar.gz"
        with archive.open("ab") as handle:
            handle.write(b"damaged\n")
        result = self.install("9.0.2", expect_ok=False)
        self.assertIn("checksum mismatch", result.stderr)
        self.assertFalse((self.share / "9.0.2").exists())

    def test_a_command_that_is_not_our_symlink_is_never_replaced(self):
        occupied = self.tmp / "occupied"
        occupied.mkdir()
        (occupied / "jaic").touch()
        result = self.install("9.0.1", bin_dir=occupied, expect_ok=False)
        self.assertIn("is not a symlink", result.stderr)

    def test_an_override_needs_an_explicit_version(self):
        result = self.install(expect_ok=False)
        self.assertIn("JAI_BASE_URL needs JAI_VERSION", result.stderr)

    def test_a_missing_version_says_it_could_not_download(self):
        result = self.install("0.0.0-missing", expect_ok=False)
        self.assertIn("could not download", result.stderr)


class SharedVectors(unittest.TestCase):
    """tests/installers/vectors.json, which install.ps1, the VS Code extension and the Neovim plugin also read."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(lambda: subprocess.run(["rm", "-rf", str(self.tmp)]))

    def install(self, env_extra=None, path_prefix=None):
        env = {
            k: v for k, v in os.environ.items() if not k.startswith(("JAI_", "JAIC_"))
        }
        env.update(
            JAI_BASE_URL=f"file://{self.tmp / 'release'}",
            JAI_VERSION="1.0.0",
            JAI_INSTALL_DIR=str(self.tmp / "share"),
            JAI_BIN_DIR=str(self.tmp / "bin"),
        )
        if path_prefix:
            env["PATH"] = f"{path_prefix}{os.pathsep}{env['PATH']}"
        env.update(env_extra or {})
        return subprocess.run(
            ["sh", str(ROOT / "install.sh")], env=env, capture_output=True, text=True, encoding="utf-8"
        )

    def release(self, sums_text):
        directory = self.tmp / "release" / "v1.0.0"
        directory.mkdir(parents=True, exist_ok=True)
        (directory / "SHA256SUMS").write_text(sums_text, encoding="utf-8")

    def test_the_platform_picks_the_archive(self):
        self.release("")  # no entries: the error names the archive install.sh chose
        for vector in VECTORS["platforms"]:
            sysname, machine = vector["uname"]
            if sysname == "Windows_NT":
                continue
            with self.subTest(sysname=sysname, machine=machine):
                stub = self.tmp / f"uname-{sysname}-{machine}"
                stub.mkdir()
                script = stub / "uname"
                script.write_text(
                    f'#!/bin/sh\ncase "$1" in -s) echo {sysname};; -m) echo {machine};; *) echo {sysname};; esac\n', encoding="utf-8"
                )
                script.chmod(0o755)
                result = self.install(path_prefix=str(stub))
                self.assertNotEqual(result.returncode, 0)
                if vector["asset"]:
                    self.assertIn(f"has no {vector['asset']}", result.stderr)
                else:
                    self.assertIn("no prebuilt Jai toolchain", result.stderr)

    def test_sha256sums_line_formats(self):
        if PLATFORM is None:
            self.skipTest("install.sh has no build for this platform")
        asset = f"jacket-{PLATFORM}.tar.gz"
        directory = self.tmp / "release" / "v1.0.0"
        stage = self.tmp / "stage" / f"jacket-{PLATFORM}"
        stage.mkdir(parents=True)
        for tool in TOOLS:
            (stage / tool).write_text("#!/bin/sh\n", encoding="utf-8")
            (stage / tool).chmod(0o755)
        directory.mkdir(parents=True)
        with tarfile.open(directory / asset, "w:gz") as tar:
            tar.add(stage, arcname=f"jacket-{PLATFORM}")
        digest = sha256_bytes((directory / asset).read_bytes())
        for case in VECTORS["sha256sums_lines"]:
            with self.subTest(case["name"]):
                line = case["line"].format(
                    hash=digest, HASH=digest.upper(), asset=asset
                )
                self.release(line + "\n")
                result = self.install()
                if case["accepted"]:
                    self.assertEqual(result.returncode, 0, result.stderr)
                else:
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn(f"has no {asset}", result.stderr)
                subprocess.run(
                    ["rm", "-rf", str(self.tmp / "share"), str(self.tmp / "bin")]
                )


class LatestWithWget(unittest.TestCase):
    """The latest release, asked with a BusyBox `wget`, which knows no `--max-redirect`."""

    def test_the_version_comes_from_the_redirect(self):
        with tempfile.TemporaryDirectory() as scratch:
            fake = Path(scratch) / "wget"
            fake.write_text(
                "#!/bin/sh\n"
                'for a in "$@"; do case "$a" in --max-redirect*) echo "wget: unrecognized option: $a" >&2; exit 1;; --help) exit 0;; esac; done\n'
                "echo '  Location: https://github.com/matteopolak/jacket/releases/tag/v9.9.9' >&2\n",
                encoding="utf-8",
            )
            fake.chmod(0o755)
            # `command -v curl` finds nothing, so the script takes its wget path.
            script = (
                'command() { [ "$2" != curl ]; }\nREPO=matteopolak/jacket\n'
                "fail() { echo \"$*\" >&2; exit 1; }\n"
                'for f in wget_tls latest_version; do eval "$(sed -n "/^$f()/,/^}/p" install.sh)"; done\n'
                "latest_version"
            )
            env = {**os.environ, "PATH": f"{scratch}{os.pathsep}{os.environ['PATH']}"}
            result = subprocess.run(["sh", "-c", script], cwd=ROOT, env=env, capture_output=True, text=True, encoding="utf-8")
            self.assertEqual((result.returncode, result.stdout.strip()), (0, "9.9.9"), result.stderr)


class WgetOptions(unittest.TestCase):
    """The options `install.sh` gives wget, which has no curl to hold it to https and TLS 1.2."""

    def options(self, help_text):
        with tempfile.TemporaryDirectory() as scratch:
            fake = Path(scratch) / "wget"
            fake.write_text(f"#!/bin/sh\ncat <<'END'\n{help_text}\nEND\n", encoding="utf-8")
            fake.chmod(0o755)
            script = "sed -n '/^wget_tls()/,/^}/p' install.sh > \"$1/fn.sh\"; . \"$1/fn.sh\"; wget_tls"
            env = {**os.environ, "PATH": f"{scratch}{os.pathsep}{os.environ['PATH']}"}
            result = subprocess.run(
                ["sh", "-c", script, "sh", scratch], cwd=ROOT, env=env, capture_output=True, text=True, encoding="utf-8"
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            return result.stdout.split()

    def test_gnu_wget_is_held_to_https_and_tls_1_2(self):
        self.assertEqual(
            self.options("  --https-only  follow only HTTPS links"),
            ["--https-only", "--secure-protocol=TLSv1_2"],
        )

    def test_a_wget_without_those_options_gets_none(self):
        self.assertEqual(self.options("BusyBox v1.36 multi-call binary.\nUsage: wget [-qc] URL"), [])


if __name__ == "__main__":
    unittest.main()
