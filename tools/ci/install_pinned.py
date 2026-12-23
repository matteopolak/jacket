#!/usr/bin/env python3
"""Install a tool at the version .github/pins.json pins, verifying what it downloads.

    install_pinned.py just | nextest | llvm-cov | cargo-mutants | cargo-machete | cargo-deny   prebuilt tool into $CARGO_HOME/bin
    install_pinned.py rust [--nightly [--activate]] [--component NAME]... [--target TRIPLE]...
    install_pinned.py llvm-release ARCHIVE   ({version} in ARCHIVE is the pinned LLVM version)

The prebuilt tools are downloaded, compared with the SHA-256 in pins.json for this platform and only then
unpacked into `${CARGO_HOME:-~/.cargo}/bin`, which is on PATH wherever rustup is. A platform without a
pinned checksum fails with the `cargo install --locked` command to use instead.

`rust` installs the channel rust-toolchain.toml names (minimal profile) from this checkout, so the
channel is written in one place. `--nightly` installs the pinned `rust_nightly` of pins.json instead, for
the jobs that need one (Miri, cargo-fuzz, the sanitizers and the nightly rustfmt); `--activate` also appends
RUSTUP_TOOLCHAIN to $GITHUB_ENV so the later steps' `cargo` is that nightly.

`llvm-release` downloads the official LLVM release archive ARCHIVE (kept in $RUNNER_TEMP/llvm-download,
retried; nothing caches it between runs), unpacks it into $RUNNER_TEMP/llvm and appends the llvm-sys prefix
variable (LLVM_SYS_<major><minor>_PREFIX, see pins.llvm_env) and LLVM_PREFIX to $GITHUB_ENV. It serves ci.yml's Windows setup and release.yml's static builds.
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
import tarfile
import tempfile
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from ci import pins
from toolkit.download import fetch, fetch_to
from toolkit.hashing import sha256_bytes
from toolkit.host import exe_name, host_cpu, host_os
from toolkit.repo import ROOT


@dataclass(frozen=True)
class Prebuilt:
    """A release archive of one cargo subcommand: `url` takes {version} and the platform's {target}."""

    version_pin: str
    url: str
    # host ("linux-x64", "linux-arm64", "macos", "windows-x64") -> (the {target} in the url, the pins.json key of its SHA-256)
    hosts: dict[str, tuple[str, str]]
    binary: str
    version_command: list[str]
    # Archive members to unpack (None: all). `just`'s archive also holds docs and completions.
    members: tuple[str, ...] | None = None
    # Leading path components to drop from every member (the archive's top directory).
    strip: int = 0


PREBUILT = {
    "just": Prebuilt(
        version_pin="just",
        url="https://github.com/casey/just/releases/download/{version}/just-{version}-{target}.tar.gz",
        hosts={
            "linux-x64": ("x86_64-unknown-linux-musl", "just_sha256_linux_x64"),
            "linux-arm64": ("aarch64-unknown-linux-musl", "just_sha256_linux_arm64"),
            "macos-x64": ("x86_64-apple-darwin", "just_sha256_macos_x64"),
            "macos-arm64": ("aarch64-apple-darwin", "just_sha256_macos_arm64"),
        },
        binary="just",
        version_command=["--version"],
        members=("just",),
    ),
    "nextest": Prebuilt(
        version_pin="nextest",
        url="https://get.nexte.st/{version}/{target}",
        hosts={
            "linux-x64": ("linux", "nextest_sha256_linux_x64"),
            "linux-arm64": ("linux-arm", "nextest_sha256_linux_arm64"),
            "macos": ("mac", "nextest_sha256_macos"),
            "windows-x64": ("x86_64-pc-windows-msvc.tar.gz", "nextest_sha256_windows_x64"),
            "windows-arm64": ("aarch64-pc-windows-msvc.tar.gz", "nextest_sha256_windows_arm64"),
        },
        binary="cargo-nextest",
        version_command=["nextest", "--version"],
    ),
    "cargo-machete": Prebuilt(
        version_pin="cargo_machete",
        url="https://github.com/bnjbvr/cargo-machete/releases/download/v{version}/cargo-machete-v{version}-{target}.tar.gz",
        hosts={"linux-x64": ("x86_64-unknown-linux-musl", "cargo_machete_sha256_linux_x64")},
        binary="cargo-machete",
        version_command=["--version"],
        members=("cargo-machete",),
        strip=1,
    ),
    "cargo-deny": Prebuilt(
        version_pin="cargo_deny",
        url="https://github.com/EmbarkStudios/cargo-deny/releases/download/{version}/cargo-deny-{version}-{target}.tar.gz",
        hosts={"linux-x64": ("x86_64-unknown-linux-musl", "cargo_deny_sha256_linux_x64")},
        binary="cargo-deny",
        version_command=["--version"],
        members=("cargo-deny",),
        strip=1,
    ),
    "llvm-cov": Prebuilt(
        version_pin="llvm_cov",
        url="https://github.com/taiki-e/cargo-llvm-cov/releases/download/v{version}/cargo-llvm-cov-{target}.tar.gz",
        hosts={
            "linux-x64": ("x86_64-unknown-linux-gnu", "llvm_cov_sha256_linux_x64"),
            "linux-arm64": ("aarch64-unknown-linux-gnu", "llvm_cov_sha256_linux_arm64"),
            "macos": ("universal-apple-darwin", "llvm_cov_sha256_macos"),
        },
        binary="cargo-llvm-cov",
        version_command=["llvm-cov", "--version"],
    ),
    "cargo-mutants": Prebuilt(
        version_pin="cargo_mutants",
        url="https://github.com/sourcefrog/cargo-mutants/releases/download/v{version}/cargo-mutants-{target}.tar.gz",
        hosts={
            "linux-x64": ("x86_64-unknown-linux-gnu", "cargo_mutants_sha256_linux_x64"),
        },
        binary="cargo-mutants",
        version_command=["mutants", "--version"],
    ),
}


def host_key() -> str:
    """"linux-x64", "linux-arm64", "macos-x64", "macos-arm64", "windows-x64" or "windows-arm64"."""
    return f"{host_os()}-{host_cpu()}"


def cargo_bin() -> Path:
    return Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo") / "bin"


def install_prebuilt(name: str, manifest: dict, dest: Path) -> None:
    tool = PREBUILT[name]
    version = manifest[tool.version_pin]
    host = host_key()
    # A tool with one archive for every Mac (a universal binary) lists the host as "macos".
    entry = tool.hosts.get(host) or tool.hosts.get(host.split("-")[0])
    if entry is None:
        crate = name if name.startswith("cargo-") else f"cargo-{name}"
        sys.exit(
            f"no prebuilt {name} pinned for {host}; use cargo install --locked {crate}@{version}"
        )
    target, key = entry
    body = fetch(tool.url.format(version=version, target=target), attempts=4)
    actual = sha256_bytes(body)
    if actual != manifest[key]:
        sys.exit(
            f"{name} {version} ({target}): checksum {actual} does not match {key} in .github/pins.json"
        )
    dest.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(suffix=".tgz", delete=False) as archive:
        archive.write(body)
    try:
        with tarfile.open(archive.name, "r:gz") as tar:
            extract(tar, dest, strip=tool.strip, members=tool.members)
    finally:
        os.unlink(archive.name)
    subprocess.run([str(dest / exe_name(tool.binary, host.split("-")[0])), *tool.version_command], check=True)


def extract(
    tar: tarfile.TarFile,
    dest: Path,
    strip: int = 0,
    members: tuple[str, ...] | None = None,
) -> None:
    """Unpack `tar` into `dest`, dropping `strip` leading path components of every member (symbolic links stay as they are).
    With `members`, only the entries of those names are unpacked. A folder gets the system's own access, not the mode
    the archive gives it: Python makes a folder with a mode as 0o700 first, which on Windows cuts it off from the
    access granted on its parent, so a sandboxed program could not read it."""
    for member in tar:
        parts = Path(member.name).parts[strip:]
        if not parts or (members is not None and Path(*parts).as_posix() not in members):
            continue
        member.name = Path(*parts).as_posix()
        if member.islnk():  # a hard link names another member of the archive
            member.linkname = Path(*Path(member.linkname).parts[strip:]).as_posix()
        if member.isdir() and hasattr(tarfile, "tar_filter"):
            member.mode = None
        tar.extract(
            member,
            dest,
            **({"filter": "tar"} if hasattr(tarfile, "tar_filter") else {}),
        )


def rust_channel(root: Path) -> str:
    match = re.search(
        r'^channel *= *"(.*)"', (root / "rust-toolchain.toml").read_text(encoding="utf-8"), re.M
    )
    if not match:
        sys.exit("no channel in rust-toolchain.toml")
    return match.group(1)


def install_rust(
    root: Path, components: list[str], targets: list[str], channel: str | None = None
) -> None:
    channel = channel or rust_channel(root)
    command = ["rustup", "toolchain", "install", channel, "--profile", "minimal"]
    for component in components:
        command += ["--component", component]
    subprocess.run(command, check=True)
    for target in targets:
        subprocess.run(
            ["rustup", "target", "add", target, "--toolchain", channel], check=True
        )


def install_llvm_release(manifest: dict, archive: str) -> None:
    version = manifest["llvm"]
    archive = archive.replace("{version}", version)
    temp = Path(os.environ["RUNNER_TEMP"])
    download_dir = temp / "llvm-download"
    llvm = temp / "llvm"
    if not (download_dir / archive).is_file():
        fetch_to(
            f"https://github.com/llvm/llvm-project/releases/download/llvmorg-{version}/{archive}",
            download_dir / archive,
        )
    llvm.mkdir(parents=True, exist_ok=True)
    with tarfile.open(download_dir / archive, "r:xz") as tar:
        extract(tar, llvm, strip=1)
    with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as env:
        env.write(f"{pins.llvm_env(manifest)['LLVM_SYS_PREFIX_VAR']}={llvm.as_posix()}\n")
        env.write(f"LLVM_PREFIX={llvm.as_posix()}\n")
    config = (
        llvm / "bin" / ("llvm-config.exe" if host_os() == "windows" else "llvm-config")
    )
    print(
        subprocess.run(
            [str(config), "--version"], check=True, capture_output=True, text=True, encoding="utf-8"
        ).stdout.strip()
    )
    libs = subprocess.run(
        [str(config), "--link-static", "--system-libs"],
        check=True,
        capture_output=True,
        text=True, encoding="utf-8",
    )
    print("system libraries:", libs.stdout.strip())


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    sub = parser.add_subparsers(dest="tool", required=True)
    for name in PREBUILT:
        sub.add_parser(name)
    rust = sub.add_parser("rust")
    rust.add_argument("--component", action="append", default=[], metavar="NAME")
    rust.add_argument("--target", action="append", default=[], metavar="TRIPLE")
    rust.add_argument("--nightly", action="store_true")
    rust.add_argument("--activate", action="store_true")
    sub.add_parser("llvm-release").add_argument("archive")
    args = parser.parse_args(argv)
    manifest = pins.load()
    if args.tool in PREBUILT:
        install_prebuilt(args.tool, manifest, cargo_bin())
    elif args.tool == "rust":
        if args.activate and not args.nightly:
            parser.error("--activate needs --nightly")
        channel = manifest["rust_nightly"] if args.nightly else None
        install_rust(ROOT, args.component, args.target, channel)
        if args.activate:
            with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as env_file:
                env_file.write(f"RUSTUP_TOOLCHAIN={channel}\n")
    else:
        install_llvm_release(manifest, args.archive)
    return 0


if __name__ == "__main__":
    sys.exit(main())
