"""`just setup` stops on what a person must install, installs the rest, and does nothing the second time."""

import contextlib
import io
import unittest
from pathlib import Path
from unittest import mock

import dev_setup
from toolkit import prereqs

CHANNEL = dev_setup.install_pinned.rust_channel(dev_setup.ROOT)
NIGHTLY = dev_setup.rust.nightly()


class Installed:
    """What `rustup` reports; `calls` records what was installed."""

    def __init__(self, toolchains=(), components=(), targets=()):
        self.toolchains, self.components, self.targets = toolchains, components, targets

    def __call__(self, *command):
        listed = {"toolchain": self.toolchains, "component": self.components, "target": self.targets}[command[0]]
        return "".join(f"{name}\n" for name in listed)


class RustTests(unittest.TestCase):
    def test_installs_what_is_missing_in_one_command(self):
        command = dev_setup.rust_install("1.2.3", ["rustfmt", "clippy"], ["a-b-c"], Installed())
        self.assertEqual(command, ["rustup", "toolchain", "install", "1.2.3", "--profile", "minimal",
                                   "--component", "rustfmt,clippy", "--target", "a-b-c"])

    def test_nothing_to_install_when_all_is_there(self):
        there = Installed(["1.2.3-x86_64-unknown-linux-gnu (default)"],
                          ["rustfmt-x86_64-unknown-linux-gnu", "clippy-x86_64-unknown-linux-gnu"], ["a-b-c"])
        self.assertIsNone(dev_setup.rust_install("1.2.3", ["rustfmt", "clippy"], ["a-b-c"], there))

    def test_another_toolchain_is_not_the_pinned_one(self):
        there = Installed(["1.2.30-x86_64-unknown-linux-gnu"])
        self.assertIsNotNone(dev_setup.rust_install("1.2.3", [], [], there))


class SetupTests(unittest.TestCase):
    def setup_run(self, *, needs=(), system="linux", environ=None, ready=True, nextest=True):
        machine = prereqs.Machine(system=system, cpu="x64", environ=environ or {})
        commands, downloads, tools = [], [], []
        installed = Installed([f"{CHANNEL}-x", f"{NIGHTLY}-x"], ["rustfmt-x", "clippy-x"],
                              ["x86_64-pc-windows-msvc", "aarch64-apple-darwin"])
        out = io.StringIO()
        with mock.patch.object(dev_setup.prereqs, "check", return_value=list(needs)), \
                mock.patch.object(dev_setup, "rustup_list", installed), \
                mock.patch.object(dev_setup.subprocess, "run", side_effect=lambda c, **_: commands.append(c)), \
                mock.patch.object(dev_setup.shutil, "which", return_value="/bin/cargo-nextest" if nextest else None), \
                mock.patch.object(dev_setup.llvm_release, "is_ready", return_value=ready), \
                mock.patch.object(dev_setup.llvm_release, "ensure_cached",
                                  side_effect=lambda *a: downloads.append(a[0]) or Path("/c")), \
                mock.patch.object(dev_setup.install_pinned, "install_prebuilt",
                                  side_effect=lambda name, *_: tools.append(name)), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            status = dev_setup.setup(machine)
        return status, commands, downloads, tools, out.getvalue()

    def test_stops_before_installing_when_something_required_is_missing(self):
        status, commands, downloads, tools, out = self.setup_run(
            needs=[prereqs.Need("git not found", "sudo apt install git")], system="windows", ready=False,
            nextest=False)
        self.assertEqual((status, commands, downloads, tools), (1, [], [], []))
        self.assertIn("sudo apt install git", out)

    def test_a_second_run_installs_nothing(self):
        status, commands, downloads, tools, _ = self.setup_run(system="windows")
        self.assertEqual((status, commands, downloads, tools), (0, [], [], []))

    def test_windows_downloads_llvm_once(self):
        status, _, downloads, _, _ = self.setup_run(system="windows", ready=False)
        self.assertEqual((status, downloads), (0, ["x64"]))

    def test_keeps_the_llvm_the_person_set(self):
        environ = {dev_setup.llvm.sys_prefix_var(): "D:/llvm"}
        self.assertEqual(self.setup_run(system="windows", environ=environ, ready=False)[2], [])

    def test_other_systems_download_no_llvm(self):
        self.assertEqual(self.setup_run(system="macos", ready=False)[2], [])

    def test_installs_the_missing_test_runner(self):
        self.assertEqual(self.setup_run(nextest=False)[3], ["nextest"])

    def test_missing_hook_tools_are_named_and_do_not_stop_setup(self):
        status, *_, out = self.setup_run(needs=[prereqs.Need("shellcheck", "brew install shellcheck", required=False)])
        self.assertEqual(status, 0)
        self.assertIn("brew install shellcheck", out)


if __name__ == "__main__":
    unittest.main()
