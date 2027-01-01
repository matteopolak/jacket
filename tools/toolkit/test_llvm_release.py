import io
import json
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from toolkit import llvm_release
from toolkit.hashing import sha256_bytes
from toolkit.repo import ROOT

PINS = json.loads((ROOT / ".github/pins.json").read_text(encoding="utf-8"))
WINDOWS_X64 = "clang+llvm-{version}-x86_64-pc-windows-msvc.tar.xz"


def archive_bytes(files: dict[str, bytes]) -> bytes:
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode="w:xz") as tar:
        for name, body in files.items():
            info = tarfile.TarInfo(name)
            info.size = len(body)
            tar.addfile(info, io.BytesIO(body))
    return out.getvalue()


class Checksums(unittest.TestCase):
    def test_every_archive_the_release_and_the_setup_use_has_a_pinned_checksum(self):
        workflow = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
        used = {line.split(":", 1)[1].strip() for line in workflow.splitlines() if line.strip().startswith("llvm:")}
        used = {name for name in used if name.endswith(".tar.xz")}  # not conda-forge, not an expression
        self.assertTrue(used)
        for archive in used:
            self.assertIn(archive, llvm_release.ARCHIVES)
            self.assertRegex(PINS[llvm_release.ARCHIVES[archive]], r"^[0-9a-f]{64}$")

    def test_an_archive_without_a_checksum_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(SystemExit, "no checksum"):
                llvm_release.download("other-{version}.tar.xz", PINS, Path(tmp))

    def test_a_download_that_does_not_match_is_removed(self):
        with tempfile.TemporaryDirectory() as tmp:
            def fake(url, path, **_):
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"not llvm")

            with mock.patch.object(llvm_release, "fetch_to", fake), \
                    mock.patch.object(llvm_release, "content_length", return_value=8):
                with self.assertRaisesRegex(SystemExit, "checksum"):
                    llvm_release.download(WINDOWS_X64, PINS, Path(tmp))
            self.assertEqual(list(Path(tmp).iterdir()), [])


class Cache(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.body = archive_bytes({"clang+llvm/bin/llvm-config.exe": b"x"})
        self.manifest = dict(PINS, llvm_sha256_windows_x64=sha256_bytes(self.body))
        self.downloads = 0

        def fake(url, path, **_):
            self.downloads += 1
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(self.body)

        for name, value in (("fetch_to", fake), ("content_length", lambda url: len(self.body))):
            patch = mock.patch.object(llvm_release, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def test_the_second_run_downloads_and_prepares_nothing(self):
        prepared = []
        with mock.patch.object(llvm_release, "prepare_windows", prepared.append):
            first = llvm_release.ensure_cached("x64", self.manifest, self.root)
            second = llvm_release.ensure_cached("x64", self.manifest, self.root)
        self.assertEqual(first, second)
        self.assertEqual(first, llvm_release.cached_prefix("x64", self.manifest, self.root))
        self.assertTrue((first / "bin/llvm-config.exe").is_file())
        self.assertEqual((self.downloads, len(prepared)), (1, 1))
        # The archive is not kept beside what it unpacked to.
        self.assertEqual(list((self.root / "downloads").glob("*.xz")), [])

    def test_a_preparation_that_failed_is_done_again_not_used(self):
        with mock.patch.object(llvm_release, "prepare_windows", side_effect=RuntimeError("clang failed")):
            with self.assertRaisesRegex(RuntimeError, "clang failed"):
                llvm_release.ensure_cached("x64", self.manifest, self.root)
        prefix = llvm_release.cached_prefix("x64", self.manifest, self.root)
        self.assertFalse(llvm_release.is_ready(prefix))
        with mock.patch.object(llvm_release, "prepare_windows", lambda llvm: None):
            llvm_release.ensure_cached("x64", self.manifest, self.root)
        self.assertTrue(llvm_release.is_ready(prefix))

    def test_the_folder_changes_with_the_version_and_the_cpu(self):
        x64 = llvm_release.cached_prefix("x64", PINS, self.root)
        self.assertNotEqual(x64, llvm_release.cached_prefix("arm64", PINS, self.root))
        self.assertNotEqual(x64, llvm_release.cached_prefix("x64", dict(PINS, llvm="23.1.9"), self.root))


class Prepare(unittest.TestCase):
    """`prepare_windows` with stand-ins for clang, llvm-lib and llvm-config."""

    def run_prepare(self, system_libs: str) -> tuple[Path, list[list[str]]]:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        llvm = Path(tmp.name)
        (llvm / "lib").mkdir()
        (llvm / "bin").mkdir()
        commands = []

        def run(command, **_):
            command = [str(part) for part in command]
            commands.append(command)
            name = Path(command[0]).name
            if name.startswith("llvm-lib"):
                Path(command[1].removeprefix("/out:")).write_bytes(b"lib")
            elif "--host-target" in command:
                return mock.Mock(stdout="x86_64-pc-windows-msvc\n")
            elif "--system-libs" in command:
                return mock.Mock(stdout=system_libs + "\r\n")
            return mock.Mock(stdout="")

        def sources(url, sha256, prefix, work):
            root = work / prefix
            for folder in (root, root / "common", root / "compress", root / "decompress"):
                folder.mkdir(parents=True, exist_ok=True)
                (folder / "a.c").write_text("", encoding="utf-8")
            return root

        with mock.patch.object(llvm_release, "fetch_sources", sources):
            llvm_release.prepare_windows(llvm, run=run)
        return llvm, commands

    def test_it_supplies_the_missing_libraries_and_the_llvm_config_front(self):
        llvm, commands = self.run_prepare("psapi.lib zs.lib zstd_static.lib xml2s.lib")
        for library in ("xml2s.lib", "zs.lib", "zstd_static.lib"):
            self.assertTrue((llvm / "lib" / library).is_file(), library)
        compiles = [c for c in commands if "-c" in c]
        self.assertTrue(compiles)
        for command in compiles:
            self.assertIn("--target=x86_64-pc-windows-msvc", command)
            self.assertIn("-fms-runtime-lib=static", command)
        shim = [c for c in commands if any(part.endswith("llvm-config-shim.c") for part in c)]
        self.assertEqual(len(shim), 1)
        self.assertTrue(shim[0][-1].endswith(f"llvm-config-{PINS['llvm'].split('.')[0]}.exe"))

    def test_a_system_library_that_is_still_a_path_or_absent_fails(self):
        with self.assertRaisesRegex(SystemExit, "S:/llvm/zstd.lib"):
            self.run_prepare("psapi.lib S:/llvm/zstd.lib")
        with self.assertRaisesRegex(SystemExit, "gone.lib"):
            self.run_prepare("gone.lib")


if __name__ == "__main__":
    unittest.main()
