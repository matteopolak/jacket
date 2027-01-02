"""What a person installs themselves before `just setup` can do the rest, and the command for it on their OS.

`check(Machine())` lists what is missing. A `required` need stops setup and `just build`; the others are only
needed by the commit hooks, for the files they name. Nothing here installs anything.
"""

from __future__ import annotations

import os
import shutil
import subprocess
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

from toolkit import devenv, llvm
from toolkit.host import exe_name, host_cpu, host_os

__all__ = ["Machine", "Need", "build_needs", "check", "llvm_instructions"]

MIN_JUST = (1, 58)
MIN_NODE = 24
BUILD_TOOLS = "Microsoft.VisualStudio.2022.BuildTools"


@dataclass(frozen=True)
class Need:
    what: str
    fix: str
    required: bool = True


class Machine:
    """The machine being checked; tests replace its methods."""

    def __init__(self, system: str | None = None, cpu: str | None = None, environ: Mapping[str, str] | None = None):
        self.system = system or host_os()
        self.cpu = cpu or host_cpu()
        self.environ = os.environ if environ is None else environ

    def which(self, name: str) -> str | None:
        return shutil.which(name)

    def run(self, *command: object, stdin: str | None = None) -> tuple[int, str]:
        try:
            done = subprocess.run([str(c) for c in command], input=stdin, capture_output=True, text=True,
                                  encoding="utf-8", timeout=120)
        except (OSError, subprocess.SubprocessError):
            return 127, ""
        return done.returncode, done.stdout

    def is_file(self, path: str | Path) -> bool:
        return Path(path).is_file()

    def distro(self) -> str:
        """`debian` (with Ubuntu and what derives from them) or the ID of /etc/os-release."""
        try:
            text = Path("/etc/os-release").read_text(encoding="utf-8")
        except OSError:
            return ""
        fields = dict(line.split("=", 1) for line in text.splitlines() if "=" in line)
        ids = (fields.get("ID", "") + " " + fields.get("ID_LIKE", "")).replace('"', "").split()
        return "debian" if "debian" in ids or "ubuntu" in ids else (ids[0] if ids else "")

    def llvm_prefix(self) -> Path | None:
        return devenv.llvm_prefix(self.environ, self.system, self.cpu)


def _pin(name: str) -> str:
    from ci import pins

    return pins.load()[name]


def _winget(package: str, extra: str = "") -> str:
    return f"winget install -e --id {package}{extra}"


def llvm_instructions(system: str, distro: str = "") -> str:
    """How to get the LLVM the compiler is built against."""
    major, variable = llvm.major(), llvm.sys_prefix_var()
    if system == "windows":
        return "just setup    (it downloads LLVM into your user's cache folder)"
    if system == "macos":
        return f"brew install llvm@{major} lld    (Homebrew: https://brew.sh)"
    if distro == "debian":
        return ("sudo apt install wget lsb-release software-properties-common gnupg\n"
                "wget https://apt.llvm.org/llvm.sh\n"
                f"sudo bash llvm.sh {major}\n"
                f"sudo apt install llvm-{major}-dev libclang-{major}-dev libpolly-{major}-dev "
                f"libclang-rt-{major}-dev zlib1g-dev libzstd-dev")
    return (f"install LLVM {llvm.major_minor()} with its development files, clang, the libclang headers and lld from "
            f"your distribution; if `llvm-config` of that version is not on PATH, set {variable} to the install")


def _llvm_needs(machine: Machine) -> list[Need]:
    system, variable = machine.system, llvm.sys_prefix_var()
    how = llvm_instructions(system, machine.distro() if system == "linux" else "")
    prefix = machine.llvm_prefix()
    major = llvm.major()
    if system == "windows":
        chosen = next((machine.environ[n] for n in (variable, "LLVM_PREFIX") if machine.environ.get(n)), None)
        # Unset, setup downloads and prepares one. Set, it must already be one the linker can use.
        if chosen and not machine.is_file(Path(chosen) / "bin" / f"llvm-config-{major}.exe"):
            return [Need(f"{chosen} is not a prepared LLVM {llvm.major_minor()} (no bin/llvm-config-{major}.exe)",
                         f"unset {variable} and LLVM_PREFIX, then run `just setup`")]
        return []
    config = prefix / "bin/llvm-config" if prefix else None
    if config is None or not machine.is_file(config):
        where = f" in {prefix}" if prefix else ""
        return [Need(f"LLVM {llvm.major_minor()} not found{where}", how)]
    version = machine.run(config, "--version")[1].strip()
    if not version.startswith(llvm.major_minor() + "."):
        return [Need(f"{config} is LLVM {version or '?'}, and the compiler needs {llvm.major_minor()}", how)]
    if not machine.is_file(prefix / "include/clang-c/Index.h"):
        return [Need(f"{prefix} has no libclang headers (include/clang-c/Index.h)", how)]
    return []


def _compiler_needs(machine: Machine) -> list[Need]:
    if machine.system == "windows":
        vswhere = Path(machine.environ.get("ProgramFiles(x86)", "C:/Program Files (x86)"),
                       "Microsoft Visual Studio/Installer", exe_name("vswhere", "windows"))
        component = "Microsoft.VisualStudio.Component.VC.Tools." + ("ARM64" if machine.cpu == "arm64" else "x86.x64")
        if machine.is_file(vswhere) and machine.run(vswhere, "-latest", "-products", "*", "-requires", component,
                                                     "-property", "installationPath")[1].strip():
            return []
        arm = " --add Microsoft.VisualStudio.Component.VC.Tools.ARM64" if machine.cpu == "arm64" else ""
        override = f' --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended{arm}"'
        return [Need("Visual Studio Build Tools with the C++ workload not found", _winget(BUILD_TOOLS, override))]
    if machine.system == "macos":
        if machine.run("xcode-select", "-p")[0] == 0:
            return []
        return [Need("Xcode's command line tools not found", "xcode-select --install")]
    debian = machine.distro() == "debian"
    needs = []
    if not (machine.which("cc") and machine.which("c++")):
        needs.append(Need("no C and C++ compiler (`cc`, `c++`)",
                          "sudo apt install build-essential" if debian else "install your distribution's GCC or Clang"))
    # What the native libraries compile against: ALSA and PulseAudio for audio output, Xlib for the clipboard.
    headers = [("alsa/asoundlib.h", "libasound2-dev", "ALSA"), ("pulse/pulseaudio.h", "libpulse-dev", "PulseAudio"),
               ("X11/Xlib.h", "libx11-dev", "Xlib")]
    absent = [(package, what) for header, package, what in headers
              if not machine.which("cc") or machine.run("cc", "-E", "-x", "c", "-", stdin=f"#include <{header}>\n")[0]]
    if absent:
        fix = ("sudo apt install " + " ".join(package for package, _ in absent) if debian else
               "install your distribution's development packages for " + " and ".join(what for _, what in absent))
        needs.append(Need("headers missing for " + " and ".join(what for _, what in absent), fix))
    return needs


def _version(text: str) -> tuple[int, ...]:
    for word in text.split():
        parts = word.lstrip("v").split(".")
        if len(parts) >= 2 and all(p.isdigit() for p in parts[:2]):
            return (int(parts[0]), int(parts[1]))
    return (0, 0)


def _hook_needs(machine: Machine) -> list[Need]:
    system = machine.system
    debian = system == "linux" and machine.distro() == "debian"

    def per_os(windows: str, macos: str, debian_command: str, otherwise: str) -> str:
        return {"windows": windows, "macos": macos}.get(system) or (debian_command if debian else otherwise)

    needs = []
    node = machine.which("node")
    if not node or _version(machine.run("node", "--version")[1])[0] < MIN_NODE:
        needs.append(Need(f"Node {MIN_NODE} or newer, to commit changes under crates/ or editors/vscode",
                          per_os(_winget("OpenJS.NodeJS.LTS"), "brew install node",
                                 "https://nodejs.org/en/download", "https://nodejs.org/en/download"), required=False))
    ruff = _pin("ruff")
    tools = [
        ("shellcheck", "shell scripts",
         per_os(_winget("koalaman.shellcheck"), "brew install shellcheck", "sudo apt install shellcheck",
                "https://www.shellcheck.net")),
        ("ruff", "Python files",
         per_os(f"python -m pip install ruff=={ruff}", "brew install ruff", f"pipx install ruff=={ruff}",
                f"pipx install ruff=={ruff}")),
        ("actionlint", "GitHub workflows",
         per_os(_winget("rhysd.actionlint"), "brew install actionlint",
                "https://github.com/rhysd/actionlint/releases", "https://github.com/rhysd/actionlint/releases")),
    ]
    needs += [Need(f"{name}, to commit changes to {files}", fix, required=False)
              for name, files, fix in tools if not machine.which(name)]
    return needs


def build_needs(machine: Machine | None = None, native: bool = True) -> list[Need]:
    """What `just build` would fail on. With `native`, the native libraries' compiler and headers too."""
    machine = machine or Machine()
    needs = []
    if not machine.which("cargo"):
        needs.append(Need("cargo not found", "install Rust with rustup (https://rustup.rs)"))
    if native:
        needs += _compiler_needs(machine)
    needs += _llvm_needs(machine)
    if machine.system == "windows":
        prefix = machine.llvm_prefix()
        config = f"bin/llvm-config-{llvm.major()}.exe"
        if not needs and (prefix is None or not machine.is_file(prefix / config)):
            needs.append(Need(f"LLVM {llvm.major_minor()} is not set up", "just setup"))
    return needs


def check(machine: Machine | None = None) -> list[Need]:
    """Everything `machine` lacks, the required needs first."""
    machine = machine or Machine()
    system = machine.system
    debian = system == "linux" and machine.distro() == "debian"
    needs = []
    if not machine.which("git"):
        command = {"windows": _winget("Git.Git"), "macos": "xcode-select --install"}.get(system)
        needs.append(Need("git not found", command or ("sudo apt install git" if debian else
                                                       "install git from your distribution")))
    if not (machine.which("rustup") and machine.which("cargo")):
        command = _winget("Rustlang.Rustup") if system == "windows" else \
            "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
        needs.append(Need("Rust's rustup and cargo not found", command))
    needs += _compiler_needs(machine)
    needs += _llvm_needs(machine)
    found = machine.run("just", "--version")[1].strip() if machine.which("just") else ""
    if _version(found) < MIN_JUST:
        needed = ".".join(map(str, MIN_JUST))
        needs.append(Need(f"{found or 'just not found'}: just {needed} or newer is needed",
                          f"cargo install --locked just@{_pin('just')}"))
    return needs + _hook_needs(machine)
