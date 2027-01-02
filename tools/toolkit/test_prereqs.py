import unittest
from pathlib import Path

from toolkit import llvm, prereqs

# A version llvm-config of the pinned release series prints.
PINNED = llvm.major_minor() + ".0"


class Machine(prereqs.Machine):
    """A machine that has only what the test says it has."""

    def __init__(self, system, tools=(), files=(), outputs=None, distro="", cpu="x64", environ=None):
        super().__init__(system=system, cpu=cpu, environ=environ or {})
        self.tools, self.files, self.outputs, self._distro = set(tools), set(files), outputs or {}, distro

    def which(self, name):
        return f"/bin/{name}" if name in self.tools else None

    def run(self, *command, stdin=None):
        name = Path(str(command[0])).name
        return self.outputs.get(name, (1, ""))

    def is_file(self, path):
        return Path(path).as_posix() in self.files

    def distro(self):
        return self._distro

    def llvm_prefix(self):
        return Path("/llvm")


def fixes(needs, required=True):
    return "\n".join(f"{need.what}\n{need.fix}" for need in needs if need.required == required)


class Missing(unittest.TestCase):
    def test_a_bare_windows_machine_is_told_the_winget_commands(self):
        text = fixes(prereqs.check(Machine("windows")))
        for wanted in ("Git.Git", "Rustlang.Rustup", "Microsoft.VisualStudio.2022.BuildTools", "VCTools",
                       "cargo install --locked just@"):
            self.assertIn(wanted, text)
        # Windows downloads LLVM itself.
        self.assertNotIn("LLVM", text)
        self.assertNotIn("brew", text)
        self.assertNotIn("apt", text)

    def test_arm64_windows_also_asks_for_the_arm64_tools(self):
        self.assertIn("VC.Tools.ARM64", fixes(prereqs.check(Machine("windows", cpu="arm64"))))

    def test_a_bare_mac(self):
        text = fixes(prereqs.check(Machine("macos")))
        for wanted in ("xcode-select --install", "brew install llvm@23 lld", "sh.rustup.rs"):
            self.assertIn(wanted, text)
        self.assertNotIn("winget", text)

    def test_a_bare_ubuntu(self):
        text = fixes(prereqs.check(Machine("linux", distro="debian")))
        for wanted in ("apt.llvm.org/llvm.sh", "llvm-23-dev", "libclang-23-dev", "build-essential",
                       "libasound2-dev", "libpulse-dev", "libx11-dev"):
            self.assertIn(wanted, text)
        self.assertNotIn("winget", text)
        self.assertNotIn("brew", text)

    def test_another_distribution_gets_no_apt_commands(self):
        text = fixes(prereqs.check(Machine("linux", distro="fedora")))
        self.assertNotIn("apt ", text)
        self.assertIn("LLVM_SYS_231_PREFIX", text)

    def test_what_the_hooks_need_is_listed_but_does_not_stop_setup(self):
        needs = prereqs.check(Machine("linux", distro="debian"))
        optional = fixes(needs, required=False)
        for wanted in ("node", "shellcheck", "ruff", "actionlint"):
            self.assertIn(wanted, optional.lower())

    def test_a_complete_mac_lacks_nothing(self):
        machine = Machine(
            "macos", tools={"git", "rustup", "cargo", "just", "node", "ruff", "shellcheck", "actionlint"},
            files={"/llvm/bin/llvm-config", "/llvm/include/clang-c/Index.h"},
            outputs={"xcode-select": (0, "/x"), "just": (0, "just 1.59.0"), "llvm-config": (0, PINNED),
                     "node": (0, "v24.1.0")})
        self.assertEqual(prereqs.check(machine), [])

    def test_an_old_just_and_an_old_llvm_are_named(self):
        machine = Machine("macos", tools={"git", "rustup", "cargo", "just"},
                          files={"/llvm/bin/llvm-config", "/llvm/include/clang-c/Index.h"},
                          outputs={"xcode-select": (0, "/x"), "just": (0, "just 1.21.0"), "llvm-config": (0, "18.1.3")})
        text = fixes(prereqs.check(machine))
        self.assertIn("just 1.21.0", text)
        self.assertIn("18.1.3", text)

    def test_a_windows_llvm_the_person_set_must_be_prepared(self):
        machine = Machine("windows", environ={"LLVM_SYS_231_PREFIX": "D:/llvm"})
        self.assertIn("unset LLVM_SYS_231_PREFIX", fixes(prereqs.check(machine)))


if __name__ == "__main__":
    unittest.main()
