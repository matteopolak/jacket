#!/usr/bin/env python3
"""Compare the tool pins with the latest upstream stable release and list the ones behind.

Checked pins (tools/ci/check_pin_updates.py):

  rust    rust-toolchain.toml channel, against the stable channel manifest on static.rust-lang.org
  llvm    `llvm` in .github/pins.json, against the llvm/llvm-project releases
  just    `just`, against the casey/just releases
  nextest `nextest`, against the nextest-rs/nextest `cargo-nextest-*` releases

Usage (from the repository root):

    python3 tools/ci/check_pin_updates.py    # print the pins that are behind

scheduled_report.py puts the same list on the wiki's Scheduled checks page. Only releases at least 14 days old count, the rule `check_action_pins.py` uses, and an
LLVM release counts only once it has every archive the release workflow downloads (its `llvm:` entries).

The Rust pin is a nightly, so it is compared by date: it is behind when it predates the stable release. The
`rust-overlay` input of flake.lock must also have been locked after that nightly, or nix cannot build the
toolchain: it is listed when it was not (a local check, no network).

Exit status: 0 done, 3 an upstream answer could not be read. Set `GITHUB_TOKEN` or `GH_TOKEN` to raise
GitHub's rate limit.

`tools/ci/check_pin_updates.py` compares the tool pins with the latest upstream stable release. The pins that are behind are listed on the wiki's Scheduled checks page. Nothing is changed in the repository.

| Pin | Where | Compared with |
| --- | --- | --- |
| rust | `channel` in `rust-toolchain.toml` | the stable channel manifest (`static.rust-lang.org/dist/channel-rust-stable.toml`) |
| llvm | `llvm` in `.github/pins.json` | releases of `llvm/llvm-project` (`llvmorg-X.Y.Z`) |
| just | `just` in `.github/pins.json` | releases of `casey/just` |
| nextest | `nextest` in `.github/pins.json` | releases of `nextest-rs/nextest` (`cargo-nextest-X.Y.Z`) |

The Rust pin is a stable release, behind when a newer stable release is out; a nightly pin would be compared by date instead. A bump also needs `flake.lock`'s `rust-overlay` to list the release; run `nix flake update rust-overlay`. For a nightly pin the check adds a `rust-overlay` row when that input was locked on or before the nightly's day; it reads only the local lock. The nightly of `rust_nightly` is not checked: it moves only when Miri, the fuzzers or rustfmt need a newer one. Versions are compared as numbers (`0.9.100` is after `0.9.99`). Prereleases and drafts are ignored, and a release counts only once it is 14 days old, as for action pins. An LLVM release also counts only once it has every archive the release workflow downloads (the `llvm:` entries of `.github/workflows/release.yml`); LLVM sometimes publishes a platform's archive weeks after the others. A new LLVM major or minor needs more than the pin; see LLVM setup.

## Run it locally

```text
python3 tools/ci/check_pin_updates.py
```
Prints each pin that is behind (`GITHUB_TOKEN` raises GitHub's rate limit). Exit status 3 means an upstream answer could not be read.

## Change it

Add a pin to `RELEASES` in `tools/ci/check_pin_updates.py` (repository, tag prefix, how many releases to read) for a GitHub-released tool. Only the newest few releases of a repository are read (the count is in `RELEASES`). Tests: `tools/ci/test_check_pin_updates.py` (recorded data, no network).
"""

import argparse
import json
import re
import sys
import urllib.error
from dataclasses import dataclass
from datetime import date, datetime, timezone
from http.client import HTTPException

from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit import github
import tomllib
from toolkit.age_policy import MIN_AGE, parse_time
from toolkit.download import fetch
from toolkit.github import LookupFailed
from toolkit.repo import ROOT

RUST_MANIFEST = "https://static.rust-lang.org/dist/channel-rust-stable.toml"
NIGHTLY = re.compile(r"nightly-(\d{4}-\d{2}-\d{2})")
# An archive the release workflow downloads: `llvm: LLVM-{version}-Linux-X64.tar.xz`.
LLVM_ARCHIVE = re.compile(r"^\s*llvm:\s*(\S*\{version\}\S*)\s*$", re.MULTILINE)
# pins.json key -> (upstream repository, release tag prefix, name shown, newest releases read). LLVM lists its
# release candidates too; just and nextest have long release notes, so a small page keeps the answer short.
RELEASES = {
    "llvm": ("llvm/llvm-project", "llvmorg-", "llvm", 30),
    "just": ("casey/just", "", "just", 10),
    "nextest": ("nextest-rs/nextest", "cargo-nextest-", "nextest", 20),
}


@dataclass(frozen=True)
class Row:
    name: str
    pinned: str
    latest: str
    where: str


def parse_version(text: str) -> tuple[int, ...]:
    """`1.58.0` as (1, 58, 0); `ValueError` for anything that is not dotted numbers."""
    if not re.fullmatch(r"\d+(\.\d+)*", text):
        raise ValueError(f"not a release version: {text!r}")
    return tuple(int(part) for part in text.split("."))


def newer(latest: str, pinned: str) -> bool:
    """Whether `latest` is a later version than `pinned`; compares numbers, so 0.9.100 is after 0.9.99."""
    return parse_version(latest) > parse_version(pinned)


def llvm_assets(workflow_text: str) -> list[str]:
    """The LLVM archives a release workflow downloads, as names with `{version}` in them."""
    return LLVM_ARCHIVE.findall(workflow_text)


def latest_release(releases: list, prefix: str, now: datetime, needed: list[str] = ()) -> str | None:
    """The highest version among the stable releases whose tag is `prefix` + dotted numbers, that are
    at least `MIN_AGE` old and that carry every file `needed` names (`{version}` filled in); None when
    there is none."""
    best = None
    for release in releases:
        tag = release.get("tag_name", "")
        if release.get("draft") or release.get("prerelease") or not tag.startswith(prefix):
            continue
        version = tag[len(prefix):]
        try:
            parse_version(version)
            published = parse_time(release["published_at"], "GitHub")
        except (ValueError, KeyError, TypeError):
            continue
        names = {asset.get("name") for asset in release.get("assets", [])}
        if any(template.format(version=version) not in names for template in needed):
            continue
        if now - published >= MIN_AGE and (best is None or newer(version, best)):
            best = version
    return best


def rust_pin(toolchain_text: str) -> str:
    """The `channel` of rust-toolchain.toml."""
    return tomllib.loads(toolchain_text)["toolchain"]["channel"]


def rust_row(channel: str, manifest: dict, now: datetime) -> Row | None:
    """A row when the pinned channel predates the stable release in `manifest` (a nightly by its date,
    a version by number); None when current or when the stable release is younger than `MIN_AGE`."""
    stable = manifest["pkg"]["rust"]["version"].split()[0]
    released = date.fromisoformat(manifest["date"])
    if now.date() - released < MIN_AGE:
        return None
    where = "rust-toolchain.toml"
    nightly = NIGHTLY.fullmatch(channel)
    if nightly:
        if date.fromisoformat(nightly.group(1)) >= released:
            return None
        return Row("rust", channel, f"stable {stable} ({released.isoformat()})", where)
    if newer(stable, channel):
        return Row("rust", channel, stable, where)
    return None


def overlay_row(channel: str, lock_text: str) -> Row | None:
    """A row when flake.lock's `rust-overlay` was locked on or before the day of the pinned nightly, and so
    may not list it (`nix flake update rust-overlay`); None for a version channel or a later lock. A lock
    without the input is a `LookupFailed`."""
    nightly = NIGHTLY.fullmatch(channel)
    if not nightly:
        return None
    try:
        stamp = json.loads(lock_text)["nodes"]["rust-overlay"]["locked"]["lastModified"]
        locked = datetime.fromtimestamp(stamp, timezone.utc).date()
    except (KeyError, TypeError, ValueError) as error:
        raise LookupFailed(f"flake.lock has no locked rust-overlay input: {error!r}") from error
    day = date.fromisoformat(nightly.group(1))
    if locked > day:
        return None
    return Row("rust-overlay", f"locked {locked.isoformat()}",
               f"a lock after {day.isoformat()}, so that it lists {channel}", "flake.lock")


def outdated(pins: dict, toolchain_text: str, manifest: dict, releases: dict, now: datetime,
             lock_text: str, needed: dict | None = None) -> list[Row]:
    """The pins behind upstream. `releases` maps a pins.json key to that repository's release list,
    `needed` a key to the files a release of it must have before it counts."""
    rows = []
    channel = rust_pin(toolchain_text)
    rust = rust_row(channel, manifest, now)
    if rust:
        rows.append(rust)
    overlay = overlay_row(channel, lock_text)
    if overlay:
        rows.append(overlay)
    for key, (_, prefix, name, count) in RELEASES.items():
        latest = latest_release(releases[key], prefix, now, (needed or {}).get(key, []))
        if latest is None:
            raise LookupFailed(f"no stable {name} release with tag {prefix}X.Y.Z in the newest {count}")
        if newer(latest, pins[key]):
            rows.append(Row(name, pins[key], latest, ".github/pins.json"))
    return rows


def gather(now: datetime) -> list[Row]:
    pins = json.loads((ROOT / ".github" / "pins.json").read_text(encoding="utf-8"))
    toolchain = (ROOT / "rust-toolchain.toml").read_text(encoding="utf-8")
    lock = (ROOT / "flake.lock").read_text(encoding="utf-8")
    try:
        manifest = tomllib.loads(fetch(RUST_MANIFEST, max_bytes=64 << 20).decode())
    except (OSError, HTTPException, ValueError, urllib.error.URLError) as error:
        raise LookupFailed(f"could not read {RUST_MANIFEST}: {error}") from error
    releases = {key: github.get(f"/repos/{repo}/releases?per_page={count}") for key, (repo, _, _, count) in RELEASES.items()}
    needed = {"llvm": llvm_assets((ROOT / ".github" / "workflows" / "release.yml").read_text(encoding="utf-8"))}
    return outdated(pins, toolchain, manifest, releases, now, lock, needed)


def main() -> int:
    argparse.ArgumentParser(description=__doc__.split("\n\n")[0]).parse_args()
    try:
        rows = gather(datetime.now(timezone.utc))
    except LookupFailed as error:
        print(error, file=sys.stderr)
        return 3
    for row in rows:
        print(f"{row.name}: pinned {row.pinned}, latest {row.latest}")
    if not rows:
        print("every pin is current")
    return 0


if __name__ == "__main__":
    sys.exit(main())
