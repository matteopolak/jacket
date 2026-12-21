#!/usr/bin/env python3
"""Download the pinned wgpu-native release into target/native-libs/<os>-<arch>/.

    python3 tools/bindings/fetch_wgpu_native.py [--platform windows-x64] [--out DIR] [--force]

`wgpu_native` in tools/bindings/sources.json pins the release tag and the sha256 of each platform's zip. The zip's
static library (`libwgpu_native.a`, Windows `wgpu_native.lib`), which `jaic` links, and
its shared library (`libwgpu_native.dylib`/`.so`, Windows `wgpu_native.dll`), which `jaic -interp`
loads, land next to the libraries tools/native_libs/build_native_libs.py builds, where `jaic` finds them
for `#library "libwgpu_native"` (stdlib/Extensions/WebGPU). The release also carries the webgpu.yml it was
built from; it must match the revision `generate.py --module WebGPU` generated the bindings from.

`--platform` and `--out` fetch another platform's libraries into any directory (the release
workflow puts them in each archive's native-libs/<platform>/).
"""

from __future__ import annotations

import argparse
import io
import sys
import tarfile
import tomllib
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from ci.rust_notices import LICENSE_FILE, render_texts
from native_libs.build_native_libs import output_dir
from repo_output import host_platform
from toolkit.download import fetch as download
from toolkit.hashing import sha256_bytes, sha256_file
from toolkit.upstream import Manifest

# What each platform needs from the zip's lib/ folder: the static library first.
LIBRARIES = {
    "macos": ("libwgpu_native.a", "libwgpu_native.dylib"),
    "linux": ("libwgpu_native.a", "libwgpu_native.so"),
    "windows": ("wgpu_native.lib", "wgpu_native.dll"),
}


def crate_notice(package: dict) -> tuple[str, str, list[str], str | None]:
    """A locked crate's (name, version, license file texts, declared license), read from its
    checksum-verified source package; nothing in it is built or run."""
    name, version = package["name"], package["version"]
    data = download(f"https://static.crates.io/crates/{name}/{name}-{version}.crate")
    if sha256_bytes(data) != package["checksum"]:
        sys.exit(f"{name} {version}: sha256 {sha256_bytes(data)}, expected {package['checksum']}")
    texts, declared = [], None
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as crate:
        for member in crate.getmembers():
            parts = member.name.split("/")
            if len(parts) != 2 or not member.isfile():
                continue
            if LICENSE_FILE.match(parts[1]):
                texts.append(crate.extractfile(member).read().decode("utf-8", "replace"))
            elif parts[1] == "Cargo.toml":
                manifest = tomllib.loads(crate.extractfile(member).read().decode())
                declared = manifest.get("package", {}).get("license")
    return name, version, texts, declared


def fetch_crate_notices(native: dict, target: Path) -> None:
    """The license texts of the Rust crates in wgpu-native's lockfile at the pinned tag, into
    `THIRD_PARTY_RUST.txt` beside its own licenses. The lockfile and each crate are
    checksum-verified; the list covers the dependencies of every platform."""
    path = target / "THIRD_PARTY_RUST.txt"
    stamp = target / "THIRD_PARTY_RUST.lock.sha256"
    if path.exists() and stamp.exists() and stamp.read_text(encoding="utf-8").strip() == native["files"]["Cargo.lock"]:
        return
    lock = download(
        f"https://raw.githubusercontent.com/{native['repository']}/{native['revision']}/Cargo.lock"
    )
    if sha256_bytes(lock) != native["files"]["Cargo.lock"]:
        sys.exit(f"Cargo.lock: sha256 {sha256_bytes(lock)}, expected {native['cargo_lock']}")
    crates = [p for p in tomllib.loads(lock.decode())["package"] if "checksum" in p]
    with ThreadPoolExecutor(4) as pool:
        entries = sorted(pool.map(crate_notice, crates))
    target.mkdir(parents=True, exist_ok=True)
    path.write_text(
        render_texts(entries, f"wgpu-native {native['revision']} (all platforms)"), encoding="utf-8"
    )
    stamp.write_text(native["files"]["Cargo.lock"] + "\n", encoding="utf-8")


def fetch_licenses(native: dict, out: Path) -> None:
    """The release zip carries no licence files, so the two wgpu-native is under (MIT and Apache-2.0)
    come from the repository at the pinned tag, checksum-verified, into `licenses/wgpu-native/`,
    with the notices of its Rust dependencies."""
    target = out / "licenses" / "wgpu-native"
    fetch_crate_notices(native, target)
    for name, digest in {name: native["files"][name] for name in native["license"]}.items():
        path = target / name
        if path.exists() and sha256_file(path) == digest:
            continue
        data = download(
            f"https://raw.githubusercontent.com/{native['repository']}/{native['revision']}/{name}"
        )
        if sha256_bytes(data) != digest:
            sys.exit(f"{name}: sha256 {sha256_bytes(data)}, expected {digest}")
        target.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


def files(plat: str) -> list[str]:
    """Every file `fetch` leaves in its output directory for `plat`, relative to it."""
    native = Manifest().pin("wgpu_native")
    notices = ["THIRD_PARTY_RUST.txt", "THIRD_PARTY_RUST.lock.sha256", *native["license"]]
    return [*LIBRARIES[plat.split("-")[0]], "wgpu_native.version",
            *(f"licenses/wgpu-native/{name}" for name in notices)]


def pinned(plat: str) -> bool:
    """Whether a wgpu-native release is pinned for `plat`."""
    return plat in Manifest().pin("wgpu_native")["assets"]


def fetch(plat: str, out: Path, force: bool = False) -> list[Path]:
    """Put `plat`'s wgpu-native libraries in `out`; returns their paths."""
    manifest = Manifest()
    native, headers = manifest.pin("wgpu_native"), manifest.pin("webgpu_headers")
    asset = native["assets"].get(plat)
    if not asset:
        sys.exit(f"no wgpu-native asset pinned for {plat}")
    names = LIBRARIES[plat.split("-")[0]]
    stamp = out / "wgpu_native.version"
    paths = [out / name for name in names]
    if (
        not force
        and stamp.exists()
        and stamp.read_text(encoding="utf-8").strip() == native["revision"]
        and all(p.exists() for p in paths)
    ):
        print(f"wgpu-native {native['revision']} already in {out}")
        fetch_licenses(native, out)
        return paths
    url = f"https://github.com/{native['repository']}/releases/download/{native['revision']}/{asset['name']}"
    print(f"downloading {url}")
    data = download(url, timeout=300)
    digest = sha256_bytes(data)
    if digest != asset["sha256"]:
        sys.exit(f"{asset['name']}: sha256 {digest}, expected {asset['sha256']}")
    with zipfile.ZipFile(io.BytesIO(data)) as zf:
        # The Windows zips have it with CRLF line endings.
        spec = zf.read("wgpu-native-meta/webgpu.yml").replace(b"\r\n", b"\n")
        if sha256_bytes(spec) != headers["files"]["webgpu.yml"]:
            sys.exit(
                "the release was built from another webgpu.yml than tools/bindings/sources.json pins; "
                "update the pin and rerun tools/bindings/generator/generate.py --module WebGPU"
            )
        out.mkdir(parents=True, exist_ok=True)
        members = {
            name.rsplit("/", 1)[-1]: name
            for name in zf.namelist()
            if name.startswith("lib/")
        }
        for name in names:
            if name not in members:
                sys.exit(f"{asset['name']} has no lib/{name}")
            (out / name).write_bytes(zf.read(members[name]))
            print(f"  {out / name}")
    stamp.write_text(native["revision"] + "\n", encoding="utf-8")
    fetch_licenses(native, out)
    return paths


def main() -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument("--platform", help="<os>-<arch> (default: this host)")
    ap.add_argument(
        "--out",
        type=Path,
        help="output directory (default: target/native-libs/<platform>)",
    )
    ap.add_argument(
        "--force",
        action="store_true",
        help="download even when the libraries are present",
    )
    args = ap.parse_args()
    plat = args.platform or host_platform()
    fetch(plat, args.out or output_dir(plat), args.force)
    return 0


if __name__ == "__main__":
    sys.exit(main())
