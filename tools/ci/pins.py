#!/usr/bin/env python3
"""Keep the tool versions that the workflows spell out equal to .github/pins.json.

GitHub Actions cannot read a file for `with:` inputs or job-level `env:`, so each pin appears as a
literal in the workflows. pins.json is the one place to change; `sync` rewrites the literals and `check`
(run by the tools tests) fails when one differs or a rule matches nothing. The stable Rust is not
here: rust-toolchain.toml is its source. `rust_nightly`, the one nightly that Miri, cargo-fuzz, the
sanitizers and rustfmt use, is read by tools/ci/install_pinned.py rust --nightly and tools/toolkit/rust.py.

    python3 tools/ci/pins.py check
    python3 tools/ci/pins.py sync
    python3 tools/ci/pins.py get KEY            # one pin
    python3 tools/ci/pins.py llvm-env           # NAME=value lines for $GITHUB_ENV or `eval`
    python3 tools/ci/pins.py xcode-env          # DEVELOPER_DIR=... of the pinned Xcode, for $GITHUB_ENV

The LLVM version is spelled out nowhere else: `llvm_env` derives the major version, the llvm-sys
prefix variable (LLVM_SYS_<major><minor>_PREFIX) and the release archive names from the one pin, and
`check` fails when the full version string appears in the workflows, scripts or docs.
"""

import json
import os
import re
import sys
from pathlib import Path


sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit import xcode
from toolkit.llvm import version_env
from toolkit.repo import ROOT

PINS = ROOT / ".github" / "pins.json"
WORKFLOWS = ".github/workflows/*.yml"
ACTIONS = ".github/actions/*/action.yml"

# pin -> [(glob, regex whose group 1 is the pinned text)]
RULES = {
    "node": [
        (WORKFLOWS, r"node-version: '(\d+)'"),
        (ACTIONS, r"node-version: '(\d+)'"),
    ],
    "python": [
        (WORKFLOWS, r"python-version: '([\d.]+)'"),
        (ACTIONS, r"python-version: '([\d.]+)'"),
    ],
    # Separate from `python`: interop.py rejects any other patch release, so tooling Python can move without it.
    "python_grpc": [(WORKFLOWS, r"GRPC_PEER_PYTHON: '([\d.]+)'")],
    "python_websocket": [(WORKFLOWS, r"WEBSOCKET_PEER_PYTHON: '([\d.]+)'")],
    "python_toml": [(WORKFLOWS, r"TOML_PYTHON_VERSION: '([\d.]+)'")],
    "cargo_fuzz": [(WORKFLOWS, r"tool: cargo-fuzz@([\d.]+)")],
    "ruff": [(WORKFLOWS, r"ruff==([\d.]+)")],
    "llvm_mingw": [(WORKFLOWS, r"LLVM_MINGW_VERSION: '(\d+)'")],
    "mesa": [(WORKFLOWS, r"MESA_VERSION: ([\d.]+)")],
    "mesa_sha256_x64": [(WORKFLOWS, r"MESA_SHA256_X64: ([0-9a-f]{64})")],
    "mesa_sha256_arm64": [(WORKFLOWS, r"MESA_SHA256_ARM64: ([0-9a-f]{64})")],
    "nvim": [(WORKFLOWS, r"NVIM_VERSION: (v[\d.]+)")],
    "nvim_sha256": [(WORKFLOWS, r"NVIM_SHA256: ([0-9a-f]{64})")],
}

# pin -> the script that reads it from pins.json itself (so no literal is spelled out elsewhere).
READ_BY = {
    "python_grpc": "tools/grpc/interop.py",
    "rust_nightly": "tools/ci/install_pinned.py",
    "llvm": "tools/ci/install_pinned.py",
    "xcode": "tools/toolkit/xcode.py",
    "llvm_sha256_windows_x64": "tools/toolkit/llvm_release.py",
    "llvm_sha256_windows_arm64": "tools/toolkit/llvm_release.py",
    "llvm_sha256_macos_arm64": "tools/toolkit/llvm_release.py",
    "llvm_sha256_linux_x64": "tools/toolkit/llvm_release.py",
    "llvm_sha256_linux_arm64": "tools/toolkit/llvm_release.py",
    "just": "tools/ci/install_pinned.py",
    "just_sha256_linux_x64": "tools/ci/install_pinned.py",
    "just_sha256_linux_arm64": "tools/ci/install_pinned.py",
    "just_sha256_macos_x64": "tools/ci/install_pinned.py",
    "just_sha256_macos_arm64": "tools/ci/install_pinned.py",
    "nextest": "tools/ci/install_pinned.py",
    "nextest_sha256_linux_x64": "tools/ci/install_pinned.py",
    "nextest_sha256_linux_arm64": "tools/ci/install_pinned.py",
    "nextest_sha256_macos": "tools/ci/install_pinned.py",
    "nextest_sha256_windows_x64": "tools/ci/install_pinned.py",
    "nextest_sha256_windows_arm64": "tools/ci/install_pinned.py",
    "llvm_cov": "tools/ci/install_pinned.py",
    "llvm_cov_sha256_linux_x64": "tools/ci/install_pinned.py",
    "llvm_cov_sha256_linux_arm64": "tools/ci/install_pinned.py",
    "llvm_cov_sha256_macos": "tools/ci/install_pinned.py",
    "cargo_machete": "tools/ci/install_pinned.py",
    "cargo_machete_sha256_linux_x64": "tools/ci/install_pinned.py",
    "cargo_deny": "tools/ci/install_pinned.py",
    "cargo_deny_sha256_linux_x64": "tools/ci/install_pinned.py",
    "cargo_mutants": "tools/ci/install_pinned.py",
    "cargo_mutants_sha256_linux_x64": "tools/ci/install_pinned.py",
    "mini_test_commit": "tools/dev/fetch_mini_test.py",
    "android_cmdline_tools": "tools/ci/install_android_sdk.py",
    "android_cmdline_tools_sha256": "tools/ci/install_android_sdk.py",
    "android_platform_tools": "tools/ci/install_android_sdk.py",
    "android_platform_tools_sha256": "tools/ci/install_android_sdk.py",
    "android_emulator": "tools/ci/install_android_sdk.py",
    "android_emulator_build": "tools/ci/install_android_sdk.py",
    "android_emulator_sha256": "tools/ci/install_android_sdk.py",
    "android_build_tools": "tools/ci/install_android_sdk.py",
    "android_platform": "tools/ci/install_android_sdk.py",
    "android_ndk": "tools/ci/install_android_sdk.py",
    "android_system_image": "tools/ci/install_android_sdk.py",
    "bundletool": "tools/ci/install_android_sdk.py",
    "bundletool_sha256": "tools/ci/install_android_sdk.py",
}


def load(path=PINS):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def llvm_env(manifest):
    """The forms of the `llvm` pin that the setup actions and scripts export (`toolkit.llvm.version_env`)."""
    return version_env(manifest["llvm"])


# Where the full LLVM version must not be spelled out (pins.json is its one home): the CI
# configuration, the scripts it runs and the docs about them.
LITERAL_DIRS = [".github", "tools", "docs"]
LITERAL_SUFFIXES = {".yml", ".yaml", ".py", ".sh", ".ps1", ".json", ".md", ".toml", ".ts"}
LITERAL_SKIP_DIRS = {"node_modules", "target", "__pycache__"}
LITERAL_ALLOWED = {".github/pins.json"}


def literal_llvm_versions(root, version):
    """The files that spell out the full LLVM `version` (as a whole number: 1.2.30 is not 1.2.3)."""
    needle = re.compile(r"(?<![\d.])" + re.escape(version) + r"(?![\d])")
    found = []
    for top in LITERAL_DIRS:
        for dirpath, dirnames, filenames in os.walk(root / top):
            dirnames[:] = [d for d in dirnames if d not in LITERAL_SKIP_DIRS]
            for name in filenames:
                path = Path(dirpath) / name
                relative = path.relative_to(root).as_posix()
                if path.suffix not in LITERAL_SUFFIXES or relative in LITERAL_ALLOWED:
                    continue
                try:
                    text = path.read_text(encoding="utf-8")
                except (OSError, UnicodeDecodeError):
                    continue
                if needle.search(text):
                    found.append(relative)
    return sorted(found)


def rewrite(text, regex, value):
    """(new text, number of matches, matches that differed)."""
    differing = 0

    def replace(match):
        nonlocal differing
        if match.group(1) != value:
            differing += 1
        return (
            match.group(0)[: match.start(1) - match.start(0)]
            + value
            + match.group(0)[match.end(1) - match.start(0) :]
        )

    new, count = re.subn(regex, replace, text)
    return new, count, differing


def run(root, pins, write):
    """Problems found; with `write`, the differing literals are rewritten instead of reported."""
    problems = []
    for pin, rules in RULES.items():
        if pin not in pins:
            problems.append(f"pins.json has no `{pin}`")
            continue
        found = 0
        for glob, regex in rules:
            for path in sorted(root.glob(glob)):
                text = path.read_text(encoding="utf-8")
                new, count, differing = rewrite(text, regex, pins[pin])
                found += count
                if differing and write:
                    path.write_text(new, encoding="utf-8")
                elif differing:
                    problems.append(
                        f"{path.relative_to(root)}: `{pin}` differs from pins.json ({pins[pin]}); run tools/ci/pins.py sync"
                    )
        if not found:
            problems.append(
                f"no workflow mentions `{pin}`: drop it from pins.json or fix its rule in tools/ci/pins.py"
            )
    for pin, script in READ_BY.items():
        if pin not in pins:
            problems.append(f"pins.json has no `{pin}`")
        elif not (root / script).is_file() or pin not in (root / script).read_text(encoding="utf-8"):
            problems.append(
                f"{script} does not read `{pin}`: fix READ_BY in tools/ci/pins.py"
            )
    if "llvm" in pins:
        for relative in literal_llvm_versions(root, pins["llvm"]):
            problems.append(
                f"{relative} spells out LLVM {pins['llvm']}: read it from pins.json (tools/ci/pins.py llvm-env)"
            )
    for pin in pins:
        if pin not in RULES and pin not in READ_BY:
            problems.append(f"pins.json `{pin}` has no rule in tools/ci/pins.py")
    return problems


def main():
    # Shell callers read these lines; keep "\n" as is so Windows adds no carriage return.
    sys.stdout.reconfigure(newline="\n")
    if len(sys.argv) == 3 and sys.argv[1] == "get":
        sys.stdout.write(f"{load()[sys.argv[2]]}\n")
        return 0
    if len(sys.argv) == 2 and sys.argv[1] == "llvm-env":
        for name, value in llvm_env(load()).items():
            sys.stdout.write(f"{name}={value}\n")
        return 0
    if len(sys.argv) == 2 and sys.argv[1] == "xcode-env":
        sys.stdout.write(f"DEVELOPER_DIR={xcode.developer_dir(load()['xcode'])}\n")
        return 0
    if len(sys.argv) != 2 or sys.argv[1] not in ("check", "sync"):
        print(__doc__, file=sys.stderr)
        return 2
    problems = run(ROOT, load(), write=sys.argv[1] == "sync")
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
