"""The official LLVM release archives: download, verify, unpack, and on Windows make linkable.

The developer setup (`tools/dev/dev.py setup`), CI's Windows setup and the release all use this, through
`ensure_cached` or `install`. Every archive is pinned by SHA-256 in `.github/pins.json`.

The official Windows release cannot be linked as shipped: `llvm-config --system-libs` names the static zstd by
its path on LLVM's build machine, and the archive lacks that library, zlib and libxml2. `prepare_windows`
builds or stands in for the libraries and compiles an `llvm-config-<major>.exe` front that reports bare names
(tools/ci/windows-llvm/llvm-config-shim.c).

    archive = llvm_release.WINDOWS["x64"]
    llvm_release.install(archive, Path("llvm"), Path("downloads"), pins)   # into a folder of the caller's
    llvm_release.ensure_cached("x64", pins)                                # into the user's cache, once
"""

from __future__ import annotations

import contextlib
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
from collections.abc import Callable
from pathlib import Path

from toolkit import llvm as llvm_install
from toolkit.archive import extract
from toolkit.download import fetch_to
from toolkit.hashing import sha256_bytes, sha256_file
from toolkit.host import cache_dir
from toolkit.repo import ROOT

__all__ = ["ARCHIVES", "WINDOWS", "cached_prefix", "download", "ensure_cached", "install", "is_ready",
           "prepare_windows"]

# The release archives in use, as release.yml names them, and the pins.json key of each one's SHA-256.
ARCHIVES = {
    "clang+llvm-{version}-x86_64-pc-windows-msvc.tar.xz": "llvm_sha256_windows_x64",
    "clang+llvm-{version}-aarch64-pc-windows-msvc.tar.xz": "llvm_sha256_windows_arm64",
    "LLVM-{version}-macOS-ARM64.tar.xz": "llvm_sha256_macos_arm64",
    "LLVM-{version}-Linux-X64.tar.xz": "llvm_sha256_linux_x64",
    "LLVM-{version}-Linux-ARM64.tar.xz": "llvm_sha256_linux_arm64",
}
WINDOWS = {
    "x64": "clang+llvm-{version}-x86_64-pc-windows-msvc.tar.xz",
    "arm64": "clang+llvm-{version}-aarch64-pc-windows-msvc.tar.xz",
}
# What an unpacked Windows release takes on disk, for the space check (23.x: 4.3 GB on x64).
WINDOWS_UNPACKED_BYTES = 4_500_000_000

SHIM = ROOT / "tools/ci/windows-llvm/llvm-config-shim.c"
# The compression libraries the Windows release was built with, built from these pinned upstream sources.
ZLIB = ("1.3.1", "9a93b2b7dfdac77ceba5a558a580e74667dd6fede4585b91eefb60f03b72df23")
ZSTD = ("1.5.7", "eb33e51f49a15e023950cd7825ca74a4a2b43db8354825ac24fc1b7ee09e6fa3")
# Windows' own import libraries among what llvm-config names; every other one must be in the release's lib/.
SDK_LIBRARIES = {"psapi.lib", "shell32.lib", "ole32.lib", "uuid.lib", "advapi32.lib", "ws2_32.lib", "ntdll.lib"}
# Written last into a cached install: without it the folder is not used.
READY = ".jacket-ready"

Run = Callable[..., "subprocess.CompletedProcess"]


def release_url(version: str, archive: str) -> str:
    return f"https://github.com/llvm/llvm-project/releases/download/llvmorg-{version}/{archive}"


def content_length(url: str) -> int | None:
    """The size the server announces for `url`, or None when it does not say."""
    try:
        with urllib.request.urlopen(urllib.request.Request(url, method="HEAD"), timeout=60) as response:
            length = response.headers.get("Content-Length")
    except OSError:
        return None
    return int(length) if length and length.isdigit() else None


def download(template: str, manifest: dict, directory: Path) -> Path:
    """The release archive `template` names (with `{version}`), downloaded into `directory` unless it is there, and
    checked against its pinned SHA-256. A file that does not match is removed."""
    key = ARCHIVES.get(template)
    if key is None or key not in manifest:
        raise SystemExit(f"no checksum is pinned for {template}: add it to ARCHIVES in tools/toolkit/llvm_release.py "
                         "and its SHA-256 to .github/pins.json")
    version = manifest["llvm"]
    name = template.replace("{version}", version)
    path = directory / name
    if not path.is_file():
        url = release_url(version, name)
        size = content_length(url)
        size_text = f" ({size / 1e9:.2f} GB)" if size else ""
        print(f"downloading {name}{size_text} from {url}", file=sys.stderr, flush=True)
        fetch_to(url, path)
    actual = sha256_file(path)
    if actual != manifest[key]:
        path.unlink()
        raise SystemExit(f"{name}: checksum {actual} does not match `{key}` in .github/pins.json; the file was removed")
    return path


def unpack(archive: Path, dest: Path) -> None:
    print(f"unpacking {archive.name} into {dest}", file=sys.stderr, flush=True)
    dest.mkdir(parents=True, exist_ok=True)
    with tarfile.open(archive, "r:xz") as tar:
        extract(tar, dest, strip=1)


def install(template: str, dest: Path, downloads: Path, manifest: dict) -> None:
    """Download, verify and unpack the archive `template` into `dest`, and make a Windows one linkable."""
    unpack(download(template, manifest, downloads), dest)
    if template in WINDOWS.values():
        prepare_windows(dest)


def cached_prefix(cpu: str, manifest: dict, root: Path | None = None) -> Path:
    """Where `ensure_cached` keeps the prepared Windows LLVM for `cpu`. The name carries the version and a hash of
    the archive's checksum and of how it is prepared, so a change to either makes a new folder."""
    preparation = [manifest[ARCHIVES[WINDOWS[cpu]]], *ZLIB, *ZSTD, SHIM.read_text(encoding="utf-8")]
    key = sha256_bytes("\n".join(preparation).encode())[:12]
    return (root or cache_dir()) / "llvm" / f"{manifest['llvm']}-{cpu}-{key}"


def is_ready(prefix: Path) -> bool:
    return (prefix / READY).is_file()


@contextlib.contextmanager
def locked(path: Path):
    """Holds a lock on the file `path`, so two checkouts never fill the cache at once."""
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "a+b") as handle:
        if sys.platform == "win32":
            import msvcrt
            import time

            handle.seek(0)
            while True:
                try:
                    msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
                    break
                except OSError:
                    time.sleep(1)
        else:
            import fcntl

            fcntl.flock(handle, fcntl.LOCK_EX)
        yield


def ensure_cached(cpu: str, manifest: dict, root: Path | None = None) -> Path:
    """The prepared Windows LLVM for `cpu` in the user's cache, which every checkout shares: downloaded and
    prepared the first time, and found there after."""
    root = root or cache_dir()
    prefix = cached_prefix(cpu, manifest, root)
    if is_ready(prefix):
        return prefix
    with locked(root / "llvm.lock"):
        if is_ready(prefix):
            return prefix
        downloads = root / "downloads"
        template = WINDOWS[cpu]
        archived = (downloads / template.replace("{version}", manifest["llvm"])).is_file()
        url = release_url(manifest["llvm"], template.replace("{version}", manifest["llvm"]))
        size = (0 if archived else content_length(url) or 0) + WINDOWS_UNPACKED_BYTES
        root.mkdir(parents=True, exist_ok=True)
        free = shutil.disk_usage(root).free
        if free < size:
            raise SystemExit(f"{root} has {free / 1e9:.1f} GB free and LLVM needs {size / 1e9:.1f} GB: free some space, "
                             "or set JACKET_CACHE_DIR to a folder on a larger drive")
        if prefix.exists():  # a run that did not finish
            shutil.rmtree(prefix)
        archive = download(template, manifest, downloads)
        unpack(archive, prefix)
        prepare_windows(prefix)
        (prefix / READY).write_text("", encoding="utf-8")
        archive.unlink()
    return prefix


def fetch_sources(url: str, sha256: str, prefix: str, work: Path) -> Path:
    """Downloads the source archive `url`, checks it, and unpacks the members under `prefix/` into `work`."""
    archive = work / "source.tar.gz"
    fetch_to(url, archive)
    actual = sha256_file(archive)
    if actual != sha256:
        raise SystemExit(f"{url}: checksum {actual}, expected {sha256}")
    with tarfile.open(archive, "r:gz") as tar:
        members = [m for m in tar.getmembers() if m.name.startswith(prefix + "/") and (m.isfile() or m.isdir())]
        tar.extractall(work, members=members, filter="data")
    archive.unlink()
    return work / prefix


def prepare_windows(llvm: Path, run: Run = subprocess.run) -> None:
    """Makes an unpacked official Windows release `llvm` linkable by llvm-sys. Needs the Visual Studio C++
    libraries, which the release's clang finds by itself."""
    bin_dir, lib_dir = llvm / "bin", llvm / "lib"
    clang, librarian, config = bin_dir / "clang.exe", bin_dir / "llvm-lib.exe", bin_dir / "llvm-config.exe"

    def capture(*command: object) -> str:
        return run([str(c) for c in command], check=True, capture_output=True, text=True, encoding="utf-8").stdout

    host = capture(config, "--host-target").strip()
    cpu = host.split("-")[0]
    if cpu not in ("x86_64", "aarch64"):
        raise SystemExit(f"{config}: unexpected LLVM host target {host!r}")
    triple = f"{cpu}-pc-windows-msvc"
    # The release is built against the static C runtime (/MT), so what is added to it is too.
    compile_flags = [f"--target={triple}", "-fms-runtime-lib=static", "-O2"]
    major = llvm_install.major()

    with tempfile.TemporaryDirectory(prefix="windows-llvm-") as scratch:
        work = Path(scratch)

        def archive(name: str, sources: list[Path], flags: list[str]) -> None:
            print(f"building {name}", file=sys.stderr, flush=True)
            objects = work / f"obj-{name}"
            objects.mkdir()
            built = []
            for source in sources:
                obj = objects / (source.stem + ".obj")
                run([str(clang), *compile_flags, *flags, "-c", str(source), "-o", str(obj)], check=True)
                built.append(str(obj))
            run([str(librarian), f"/out:{lib_dir / name}", *built], check=True)

        # libxml2: only LLVMWindowsManifest (lld, llvm-mt) uses it and jaic links nothing from there, so an
        # empty library satisfies the linker.
        if not (lib_dir / "xml2s.lib").is_file():
            empty = work / "empty.c"
            empty.write_text("", encoding="utf-8")
            archive("xml2s.lib", [empty], [])
        # zlib and zstd: LLVM's MC and Object libraries reference both, so empty stand-ins would not link.
        if not (lib_dir / "zs.lib").is_file():
            version, sha256 = ZLIB
            zlib = fetch_sources(f"https://github.com/madler/zlib/releases/download/v{version}/zlib-{version}.tar.gz",
                                 sha256, f"zlib-{version}", work)
            archive("zs.lib", sorted(zlib.glob("*.c")), ["-D_CRT_SECURE_NO_WARNINGS", "-D_CRT_NONSTDC_NO_DEPRECATE"])
        if not (lib_dir / "zstd_static.lib").is_file():
            version, sha256 = ZSTD
            # ZSTD_DISABLE_ASM: the x64 Huffman decoder in .S is GNU assembler syntax.
            zstd = fetch_sources(f"https://github.com/facebook/zstd/releases/download/v{version}/zstd-{version}.tar.gz",
                                 sha256, f"zstd-{version}/lib", work)
            sources = [s for folder in ("common", "compress", "decompress") for s in sorted((zstd / folder).glob("*.c"))]
            archive("zstd_static.lib", sources, ["-DZSTD_DISABLE_ASM"])

    # llvm-sys runs `llvm-config-<major>.exe` before `llvm-config.exe`.
    front = bin_dir / f"llvm-config-{major}.exe"
    run([str(clang), *compile_flags, str(SHIM), "-o", str(front)], check=True)
    libraries = capture(front, "--link-static", "--system-libs").split()
    unusable = [name for name in libraries
                if any(c in name for c in "/\\:") or (name not in SDK_LIBRARIES and not (lib_dir / name).is_file())]
    if unusable:
        raise SystemExit(f"{llvm}: the linker cannot find these system libraries llvm-config names: {' '.join(unusable)}")
