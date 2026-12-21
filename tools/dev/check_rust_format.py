#!/usr/bin/env python3
"""Check Cargo-managed authored Rust sources and present standalone packages."""
from fnmatch import fnmatch
from pathlib import Path
import subprocess
import sys
import tomllib

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit import rust
from toolkit.repo import ROOT


STANDALONE_MANIFESTS: tuple[str, ...] = ()


def standalone_manifests(root: Path) -> list[str]:
    return [manifest for manifest in STANDALONE_MANIFESTS if (root / manifest).is_file()]


def uncovered_packages(root: Path) -> list[str]:
    workspace = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]
    covered = {root / manifest for manifest in standalone_manifests(root)}
    for pattern in workspace["members"]:
        for directory in root.glob(pattern):
            relative = directory.relative_to(root).as_posix()
            if not any(fnmatch(relative, excluded) for excluded in workspace.get("exclude", [])):
                covered.add(directory / "Cargo.toml")

    authored = {path for path in (root / "crates").rglob("Cargo.toml")
                if "package" in tomllib.loads(path.read_text(encoding="utf-8"))}
    authored.update(root / manifest for manifest in standalone_manifests(root))
    return sorted(path.relative_to(root).as_posix() for path in authored - covered)


def rust_sources(root: Path) -> list[str]:
    """Every tracked Rust source of the workspace crates. `cargo fmt --all` reaches a file only through a `mod`
    item it can read, so a module a macro declares (`rules! { name, ... }`) is formatted by naming it.

    >>> rust_sources(ROOT)[0].startswith("crates/")
    True
    """
    listing = subprocess.run(["git", "-c", "core.quotepath=off", "ls-files", "--", "crates/**/*.rs"], cwd=root,
                             check=True, capture_output=True, text=True, encoding="utf-8").stdout
    return sorted(listing.splitlines())


def main() -> int:
    root = ROOT
    try:
        uncovered = uncovered_packages(root)
        if uncovered:
            print("Authored Rust packages missing from the declared formatter scope:", file=sys.stderr)
            for path in uncovered:
                print(f"  {path}", file=sys.stderr)
            print("Register them in the main workspace or add an explicit standalone format command.",
                  file=sys.stderr)
            return 1

        commands = [rust.cargo_fmt_command("--all", "--", "--check"),
                    rust.rustfmt_command("--edition", "2024", "--check", *rust_sources(root))]
        commands.extend(rust.cargo_fmt_command("--manifest-path", manifest, "--", "--check")
                        for manifest in standalone_manifests(root))
        # rustfmt does not add blank lines inside blocks or between items; tools/rust-spacing does.
        commands.append(["cargo", "run", "--quiet", "--locked", "-p", "rust-spacing", "--", "--check"])
        results = [subprocess.run(command, cwd=root, check=False).returncode
                   for command in commands]
        return int(any(results))
    except (OSError, ValueError, KeyError) as error:
        print(f"Rust formatting check failed: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
