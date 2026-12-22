import json
import tempfile
import unittest
from pathlib import Path

import render_packages

SUMS = "\n".join([
    f"{'a' * 64}  jacket-linux-x64.tar.gz",
    f"{'b' * 64}  jacket-macos-arm64.tar.gz",
    f"{'1' * 64}  jacket-linux-arm64.tar.gz",
    f"{'2' * 64}  jacket-macos-x64.tar.gz",
    f"{'c' * 64}  jacket-windows-x64.zip",
    f"{'d' * 64}  jacket-windows-arm64.zip",
    f"{'e' * 64}  jacket-vscode-1.2.3.vsix",
    "",
])

class RenderTests(unittest.TestCase):
    def render(self, sums=SUMS, version="1.2.3"):
        values = render_packages.substitutions(version, render_packages.parse_sums(sums), None)
        out = Path(tempfile.mkdtemp())
        paths = render_packages.render_all(values, out)
        return out, {path.relative_to(out).as_posix(): path.read_text(encoding="utf-8") for path in paths}

    def test_formula_takes_the_version_urls_and_lowercase_checksums(self):
        _, files = self.render()
        formula = files["homebrew/jacket.rb"]
        self.assertIn("for release v1.2.3.", formula)
        self.assertIn('url "https://github.com/matteopolak/jacket/releases/download/v1.2.3/jacket-macos-arm64.tar.gz"',
                      formula)
        self.assertIn(f'sha256 "{"b" * 64}"', formula)
        self.assertIn(f'sha256 "{"a" * 64}"', formula)
        self.assertIn("class Jacket < Formula", formula)
        # Every platform has its own build: no architecture requirement.
        self.assertIn('url "https://github.com/matteopolak/jacket/releases/download/v1.2.3/jacket-macos-x64.tar.gz"', formula)
        self.assertIn('url "https://github.com/matteopolak/jacket/releases/download/v1.2.3/jacket-linux-arm64.tar.gz"', formula)
        self.assertIn(f'sha256 "{"1" * 64}"', formula)
        self.assertIn(f'sha256 "{"2" * 64}"', formula)
        self.assertNotIn("depends_on arch: :", formula)
        self.assertNotIn("do\n\n", formula)

    def test_formula_installs_the_whole_archive(self):
        # A list of names drops what a release adds: the bindings generator, the built libraries, the notices.
        _, files = self.render()
        install = files["homebrew/jacket.rb"].split("def install", 1)[1].split("\n  end\n", 1)[0]
        self.assertIn('libexec.install Dir["*"]', install)
        self.assertIn('doc.install Dir["{README.md,CHANGELOG.md,THIRD_PARTY*}"]', install)
        self.assertIn('prefix.install "LICENSE", "LICENSE-EXCEPTION"', install)

    def test_scoop_manifest_takes_the_version_urls_and_checksums(self):
        _, files = self.render()
        manifest = json.loads(files["scoop/jacket.json"])
        self.assertEqual(manifest["version"], "1.2.3")
        self.assertIn("v1.2.3", " ".join(manifest["##"]))
        base = "https://github.com/matteopolak/jacket/releases/download/v1.2.3"
        x64, arm64 = manifest["architecture"]["64bit"], manifest["architecture"]["arm64"]
        self.assertEqual(x64, {"url": f"{base}/jacket-windows-x64.zip", "hash": "c" * 64,
                               "extract_dir": "jacket-windows-x64"})
        self.assertEqual(arm64, {"url": f"{base}/jacket-windows-arm64.zip", "hash": "d" * 64,
                                 "extract_dir": "jacket-windows-arm64"})
        self.assertEqual(manifest["bin"], ["jacket.exe", "jaic.exe", "jailsp.exe", "jailint.exe", "jaifmt.exe"])
        # Scoop's own updater reads the hashes from the release's SHA256SUMS, like every installer.
        self.assertEqual(manifest["autoupdate"]["hash"], {"url": "$baseurl/SHA256SUMS"})
        for arch in ("64bit", "arm64"):
            self.assertIn("/v$version/", manifest["autoupdate"]["architecture"][arch]["url"])

    def test_scoop_installs_what_install_ps1_checks_for(self):
        _, files = self.render()
        manifest = json.loads(files["scoop/jacket.json"])
        installer = (render_packages.ROOT / "install.ps1").read_text(encoding="utf-8")
        tools = installer.split("foreach ($tool in ", 1)[1].split(")", 1)[0]
        self.assertEqual([f"{tool.strip().strip(chr(39))}.exe" for tool in tools.split(",")], manifest["bin"])

    def test_missing_asset_is_an_error(self):
        for name in ("linux-x64.tar.gz", "macos-x64.tar.gz", "linux-arm64.tar.gz", "windows-arm64.zip"):
            sums = "\n".join(line for line in SUMS.splitlines() if name not in line)
            with self.assertRaisesRegex(ValueError, f"jacket-{name}"):
                self.render(sums)

    def test_malformed_input_is_an_error(self):
        with self.assertRaisesRegex(ValueError, "line 1"):
            render_packages.parse_sums("not a checksum line\n")
        with self.assertRaisesRegex(ValueError, "x.y.z"):
            self.render(version="v1.2")

    def test_main_strips_the_tag_prefix(self):
        with tempfile.TemporaryDirectory() as tmp:
            sums = Path(tmp) / "SHA256SUMS"
            sums.write_text(SUMS, encoding="utf-8")
            render_packages.main(["--version", "v1.2.3", "--sums", str(sums), "--out", tmp])
            self.assertIn("/v1.2.3/", (Path(tmp) / "homebrew" / "jacket.rb").read_text(encoding="utf-8"))

    def test_archives_are_hashed_like_sha256sum(self):
        with tempfile.TemporaryDirectory() as tmp:
            names = [asset for asset in render_packages.PLATFORM_ASSETS.values()]
            for name in names:
                (Path(tmp) / name).write_bytes(b"")
            sums = render_packages.hash_archives(tmp)
        empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        self.assertEqual(sums, {name: empty for name in names})


if __name__ == "__main__":
    unittest.main()
