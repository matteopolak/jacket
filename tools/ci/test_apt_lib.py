"""CI package sources are explicit, and failed required updates stay fatal."""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("apt_lib.sh").resolve()


@unittest.skipIf(sys.platform == "win32", "requires bash")
class AptConfiguration(unittest.TestCase):
    def run_bash(self, body, *args):
        return subprocess.run(
            [
                "bash",
                "-euo",
                "pipefail",
                "-c",
                body,
                "test",
                str(SCRIPT),
                *map(str, args),
            ],
            text=True,
            capture_output=True,
            # CI's setup-unix sets it for the job; these tests choose their own. Nor may a test
            # touch the runner's own mirror list.
            env={
                **{k: v for k, v in os.environ.items() if k != "JAI_APT_ARCHIVES"},
                "JAI_APT_MIRRORS": "/nonexistent/apt-mirrors.txt",
            }, encoding="utf-8",
        )

    def configure(self, root):
        return self.run_bash('source "$1"; sudo() { "$@"; }; apt_configure "$2"', root)

    def test_vendor_feeds_are_excluded_and_llvm_survives_reconfiguration(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            original = root / "sources.list.d"
            original.mkdir()
            ubuntu = "Types: deb\nURIs: http://archive.ubuntu.com/ubuntu\nSuites: noble\nComponents: main\nSigned-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg\n"
            (original / "ubuntu.sources").write_text(ubuntu, encoding="utf-8")
            vendor = original / "microsoft-prod.list"
            vendor.write_text(
                "deb https://packages.microsoft.com/ubuntu/24.04/prod noble main\n", encoding="utf-8"
            )
            result = self.configure(root)
            self.assertEqual(result.returncode, 0, result.stderr)
            parts = root / "jai-ci-sources.list.d"
            self.assertEqual(
                sorted(p.name for p in parts.iterdir()), ["ubuntu.sources"]
            )
            self.assertEqual((parts / "ubuntu.sources").read_text(encoding="utf-8"), ubuntu)
            llvm = parts / "jai-ci-llvm.list"
            llvm.write_text(
                "deb [signed-by=/usr/share/keyrings/jai-ci-llvm.gpg] https://apt.llvm.org/noble/ llvm-toolchain-noble-23 main\n", encoding="utf-8"
            )
            result = self.configure(root)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue(
                vendor.exists(), "the original runner configuration is preserved"
            )
            self.assertEqual(
                sorted(p.name for p in parts.iterdir()),
                ["jai-ci-llvm.list", "ubuntu.sources"],
            )
            config = (root / "apt.conf.d/80jai-ci-network").read_text(encoding="utf-8")
            self.assertIn(f'Dir::Etc::sourceparts "{parts}";', config)
            self.assertIn('Dir::Etc::sourcelist "/dev/null";', config)
            self.assertIn('APT::Update::Error-Mode "any";', config)
            self.assertIn("signed-by=", llvm.read_text(encoding="utf-8"))

    def test_legacy_ubuntu_source_list(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = "deb http://archive.ubuntu.com/ubuntu jammy main\n"
            (root / "sources.list").write_text(source, encoding="utf-8")
            result = self.configure(root)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(
                (root / "jai-ci-sources.list.d/ubuntu.list").read_text(encoding="utf-8"), source
            )

    def configure_with(self, root, env):
        return subprocess.run(
            [
                "bash",
                "-euo",
                "pipefail",
                "-c",
                'source "$1"; sudo() { "$@"; }; apt_configure "$2"',
                "test",
                str(SCRIPT),
                str(root),
            ],
            text=True,
            capture_output=True,
            env={
                **{
                    k: v
                    for k, v in os.environ.items()
                    if k.lower() not in ("http_proxy", "https_proxy", "jai_apt_archives")
                },
                "JAI_APT_MIRRORS": "/nonexistent/apt-mirrors.txt",
                **env,
            }, encoding="utf-8",
        )

    def test_a_proxy_in_the_environment_reaches_apt(self):
        # apt runs under sudo, which drops the proxy variables, so they are written into apt's own
        # configuration.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "sources.list").write_text("deb http://archive.ubuntu.com/ubuntu noble main\n", encoding="utf-8")
            result = self.configure_with(
                root, {"https_proxy": "http://proxy.test:3128", "HTTP_PROXY": "http://plain.test:8080"}
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            config = (root / "apt.conf.d/80jai-ci-network").read_text(encoding="utf-8")
            self.assertIn('Acquire::https::Proxy "http://proxy.test:3128";', config)
            self.assertIn('Acquire::http::Proxy "http://plain.test:8080";', config)

    def test_no_proxy_in_the_environment_writes_none(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "sources.list").write_text("deb http://archive.ubuntu.com/ubuntu noble main\n", encoding="utf-8")
            result = self.configure_with(root, {})
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertNotIn("Proxy", (root / "apt.conf.d/80jai-ci-network").read_text(encoding="utf-8"))

    def test_missing_base_sources_fail_before_replacing_configuration(self):
        with tempfile.TemporaryDirectory() as tmp:
            result = self.configure(tmp)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("no Ubuntu base package sources", result.stderr)
            self.assertFalse((Path(tmp) / "apt.conf.d/80jai-ci-network").exists())

    def test_failed_required_update_is_retried_and_remains_a_failure(self):
        result = self.run_bash("""source "$1"
sudo() {
  printf '%s\\n' "$*"
  [[ "$1" != timeout ]]
}
apt_get update""")
        self.assertNotEqual(result.returncode, 0)
        # A failed attempt's own output is shown on standard error.
        self.assertEqual(result.stderr.count("timeout 180 apt-get update"), 5)
        self.assertEqual(result.stdout.count("dpkg --configure -a"), 5)
        self.assertIn("attempt 5 of 5", result.stderr)

    def test_failed_attempt_moves_on_to_the_next_mirror(self):
        with tempfile.TemporaryDirectory() as tmp:
            mirrors = Path(tmp) / "apt-mirrors.txt"
            mirrors.write_text(
                "http://us-east-2.ec2.archive.ubuntu.com/ubuntu/\tpriority:1\n"
                "http://archive.ubuntu.com/ubuntu/\tpriority:2\n"
                "http://security.ubuntu.com/ubuntu/\tpriority:3\n", encoding="utf-8"
            )
            result = self.run_bash(
                """source "$1"
JAI_APT_MIRRORS="$2"
sudo() {
  [[ "$1" != timeout ]] || { head -n 1 "$JAI_APT_MIRRORS"; return 1; }
  "$@"
}
apt_get update""",
                mirrors,
            )
            self.assertNotEqual(result.returncode, 0)
            # Each failed attempt drops the mirror it used; the last one is kept.
            self.assertEqual(
                mirrors.read_text(encoding="utf-8"), "http://security.ubuntu.com/ubuntu/\tpriority:3\n"
            )
            self.assertIn("next mirror: http://archive.ubuntu.com/ubuntu/", result.stderr)

    def test_successful_command_prints_nothing(self):
        result = self.run_bash("""source "$1"
sudo() { printf 'Unpacking %s\\n' "$*"; }
apt_get install --yes llvm""")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout + result.stderr, "")

    def test_log_goes_under_tmpdir(self):
        # BSD mktemp ignores $TMPDIR when given no template.
        with tempfile.TemporaryDirectory() as tmp:
            result = self.run_bash(
                'source "$1"; sudo() { true; }; TMPDIR="$2"; export TMPDIR;'
                ' mktemp() { printf "%s\n" "$*" >&2; command mktemp "$@"; }; apt_get update',
                tmp,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue(result.stderr.startswith(tmp + "/"), result.stderr)

    def test_prefetch_downloads_each_planned_package_and_never_fails(self):
        result = self.run_bash("""source "$1"
sudo() {
  if [[ "$1" == apt-get ]]; then
    printf "'http://m/a_1.deb' a_1.deb 10 SHA256:x\\n'http://m/b_2.deb' b_2.deb 20 SHA256:y\\n"
  else
    shift 2
    [[ "$1" != curl ]] || { shift; printf 'curl %s\\n' "$*"; return 22; }
  fi
}
export -f sudo
apt_prefetch pkg""")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("/var/cache/apt/archives/a_1.deb http://m/a_1.deb", result.stdout)
        self.assertIn("/var/cache/apt/archives/b_2.deb http://m/b_2.deb", result.stdout)

    def test_prefetch_writes_into_the_cached_archive_directory(self):
        result = self.run_bash("""source "$1"
sudo() {
  if [[ "$1" == apt-get ]]; then
    printf "'http://m/a_1.deb' a_1.deb 10 SHA256:x\\n"
  else
    shift 2
    [[ "$1" != curl ]] || { shift; printf 'curl %s\\n' "$*"; }
  fi
}
export -f sudo
JAI_APT_ARCHIVES=/cache/apt apt_prefetch pkg""")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("/cache/apt/a_1.deb http://m/a_1.deb", result.stdout)

    def test_prefetch_tolerates_a_failed_plan(self):
        result = self.run_bash("""source "$1"
sudo() { return 100; }
apt_prefetch pkg""")
        self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
