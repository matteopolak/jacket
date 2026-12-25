#!/usr/bin/env python3
"""Pieces of the post-release smoke test (.github/workflows/release-smoke.yml).

Usage:
  release_smoke.py fetch   --tag vX.Y.Z --dest DIR     download this platform's archive, verify it, unpack it; prints the folder
  release_smoke.py project --bin DIR                           `jacket new`, `build`, `run` and a language-server hover with the tools in DIR
  release_smoke.py vsix    --tag vX.Y.Z --dest DIR     download the VSIX, verify it against SHA256SUMS and check its contents
  release_smoke.py vsix-store --tag vX.Y.Z --dest DIR  the same extension version from Open VSX
  release_smoke.py version --tag vX.Y.Z --bin DIR      every tool in DIR reports the release's version
  release_smoke.py bindings --bin DIR                  `generate_bindings` on a C header and on a C++ class with the tools in DIR
  release_smoke.py backend --bin DIR                   `-check` and `-interp` never open the code generation library; a build does
  release_smoke.py shipped --bin DIR                    the libraries DIR ships built: notices there, and their programs
                                                        build and run with no generator, download or network
  release_smoke.py archive --archive FILE               unpack FILE, then `project` and `shipped` on what is inside
  release_smoke.py published --run ID                  whether the release run published (its `publish` job succeeded)

`fetch` and `vsix` use `gh release download` (GH_TOKEN in the environment).

`.github/workflows/release-smoke.yml` checks that a published release installs and works from every channel on every OS. It runs when `release.yml` finishes for a tag push (a `workflow_run` trigger) and by hand (Actions, "release smoke", with a `version` tag; empty means the latest).

## Checks and channels

A release run that publishes nothing (a forced tag update, or a tag that is not the current version) finishes successfully with its `publish` job skipped. The `published` job reads that run's jobs (`release_smoke.py published --run <id>`) and, when `publish` did not succeed, posts a notice and leaves every other job skipped. A manual run skips this check.

`tools/ci/release_smoke.py` holds the shared pieces. Every install job ends with the same checks on the installed `bin` folder:

- `version`: `jacket version` lists jacket and each tool it fronts, all at the release's version.
- `bindings`: `B.generate_bindings` through `jaic -interp` on a C header, and on a C++ class with and without `-x c`.
- `shipped`: every recipe's licences and notices are beside its built library, and the recipe's test programs
  build and run with the generator, the cache and the network out of reach. A system library's program is also checked
  for each target the release fills bindings for, which leaves out i686 and s390x Linux and
  MinGW.
- `project`: `jacket new smoke`, `jacket build`, `jacket run` (prints `Hello from smoke!`), then `jailsp` is initialized, given the project's `main.jai` and asked for a hover on `main`; on macOS, `frameworks` then checks that a system framework opens by its relative path when built, interpreted and in `#run`, and that each shipped tool records the rpath for it.
- `backend`: `-check` and `-interp` never load the backend library (lazy backend) and work with `JAIC_BACKEND` pointing at nothing; where an unoptimized build takes Cranelift, which is in `jaic`, it still works there; a `-backend llvm` build with that setting fails naming the code generation library, and without it loads the library and runs. An archive with no backend library beside `jaic` skips the check.

| Job | Runners | Installs from |
| --- | --- | --- |
| `archive` | ubuntu x64/arm64, macOS arm64/Intel, Windows x64/arm64 | the platform's `jacket-<platform>` archive, verified against `SHA256SUMS` |
| `install-sh` | the Unix runners | the published `install.sh` |
| `install-ps1` | Windows x64/arm64 | the published `install.ps1` under Windows PowerShell 5.1 |
| `homebrew` | ubuntu, macOS arm64 | `brew install matteopolak/tap/jacket` and `brew test` (latest release only). The version is read from the formula file, since Homebrew 6 won't load a formula from an untrusted tap until a fully qualified install trusts it |
| `scoop` | Windows x64/arm64 | `scoop install jacket/jacket` from a fresh Scoop and the `matteopolak/scoop-bucket` bucket (latest release only) |
| `vscode` | ubuntu | the release's `.vsix` (checksum, version, bundled files) and Open VSX serving the same version |
| `neovim` | ubuntu | the newest tag of the `jacket.nvim` mirror, running the plugin's own `jai.install` in a pinned headless Neovim |

`release.yml` runs the `project` check on each archive before upload, fails a package whose `native-libs/<platform>` lacks a library the stdlib binds (`tools/ci/check_native_libs.py`), and builds small programs against the shipped libraries. A new native module should get one. The PowerShell installer's own tests (`tools/ci/test_install_ps1.ps1`) run in `ci.yml`'s `install-ps1` job.

## Adding channels and platforms

- New channel: add a job that puts the tools in a folder and runs `version` and `project`.
- New platform: add its runner to the matrices; archive names come from `platform_name()` and `asset_name()` in `release_smoke.py`.
- The project check: `project()` and `hover()` in `release_smoke.py`, using the small JSON-RPC client in `tools/toolkit/lsp.py`.
- By hand (needs `gh` and `GH_TOKEN`): `python3 tools/ci/release_smoke.py fetch --tag vX.Y.Z --dest DIR`, then `project --bin <printed folder>`.

## Pinned Neovim

`NVIM_VERSION` and `NVIM_SHA256` pin Neovim (kept in step with `ci.yml` by `tools/ci/pins.py`). Everything else comes from the release.
"""

import argparse
import json
import os
import platform
import re
import subprocess
import sys
import tarfile
import tempfile
import time
import zipfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bindings import recipe_tests
import toolchain_notices
from toolkit.download import fetch as http_fetch
from toolkit.hashing import sha256_file
from toolkit.host import exe_name
from toolkit.lsp import Lsp
from toolkit.process import run as toolkit_run

import tomllib

TOOLS = ("jaic", "jailsp", "jailint", "jaifmt", "jacket")
OPEN_VSX = "https://open-vsx.org/api/matteopolak/jacket"


def platform_name() -> str:
    system = {"Darwin": "macos", "Linux": "linux", "Windows": "windows"}[
        platform.system()
    ]
    machine = platform.machine().lower()
    arch = "arm64" if machine in ("arm64", "aarch64") else "x64"
    return f"{system}-{arch}"


def asset_name(name: str) -> str:
    return f"jacket-{name}." + ("zip" if name.startswith("windows") else "tar.gz")


def exe(tool: str) -> str:
    return exe_name(tool)


def parse_sums(text: str) -> dict[str, str]:
    """{asset: lower-case hash} from `sha256sum` output."""
    sums = {}
    for line in text.splitlines():
        m = re.fullmatch(r"([0-9a-fA-F]{64}) [ *](.+)", line.strip())
        if m:
            sums[m.group(2)] = m.group(1).lower()
    return sums


def download(tag: str, patterns: list[str], dest: Path) -> None:
    dest.mkdir(parents=True, exist_ok=True)
    command = [
        "gh",
        "release",
        "download",
        tag,
        "--repo",
        "matteopolak/jacket",
        "--clobber",
        "-D",
        str(dest),
    ]
    for pattern in patterns:
        command += ["-p", pattern]
    subprocess.run(command, check=True)


def verified(tag: str, pattern: str, dest: Path) -> Path:
    """The release asset matching `pattern`, downloaded into `dest` and checked against SHA256SUMS."""
    download(tag, [pattern, "SHA256SUMS"], dest)
    sums = parse_sums((dest / "SHA256SUMS").read_text(encoding="utf-8"))
    found = [
        p
        for p in dest.iterdir()
        if p.name != "SHA256SUMS"
        and re.fullmatch(pattern.replace(".", r"\.").replace("*", ".*"), p.name)
    ]
    if len(found) != 1:
        raise SystemExit(
            f"expected one asset matching {pattern}, found {[p.name for p in found]}"
        )
    path = found[0]
    expected = sums.get(path.name)
    if expected is None:
        raise SystemExit(f"SHA256SUMS has no line for {path.name}")
    actual = sha256_file(path)
    if actual != expected:
        raise SystemExit(
            f"{path.name}: sha256 {actual} does not match SHA256SUMS ({expected})"
        )
    print(f"{path.name}: sha256 {actual} matches SHA256SUMS", file=sys.stderr)
    return path


def fetch(tag: str, dest: Path) -> Path:
    archive = verified(tag, asset_name(platform_name()), dest)
    return unpack(archive, dest / "unpacked")


def unpack(archive: Path, unpacked: Path) -> Path:
    """The single folder `archive` holds, unpacked into the new folder `unpacked`."""
    unpacked.mkdir(parents=True)
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as z:
            z.extractall(unpacked)
    else:
        with tarfile.open(archive) as t:
            t.extractall(
                unpacked, filter="tar"
            )  # keeps the executable bits and the stdlib's symlinks; our own release
    (root,) = [p for p in unpacked.iterdir() if p.is_dir()]
    return root


def run(command, **kwargs) -> subprocess.CompletedProcess:
    return toolkit_run(command, capture=True, check=False, **kwargs)


def need(result: subprocess.CompletedProcess, what: str) -> str:
    if result.returncode:
        raise SystemExit(
            f"{what} failed ({result.returncode}):\n{result.stdout}\n{result.stderr}"
        )
    return result.stdout


def check_versions(tag: str, bin_dir: Path) -> None:
    """`jacket version` lists jacket and every tool it fronts; each line carries the release's version."""
    version = tag.removeprefix("v")
    if not (bin_dir / exe("jacket")).exists():
        raise SystemExit(f"{tag} has no jacket")
    text = need(run([bin_dir / exe("jacket"), "version"]), "jacket version")
    print(text.strip())
    lines = [line for line in text.splitlines() if line.strip()]
    stale = [line for line in lines if version not in line]
    if len(lines) < 4 or stale:
        raise SystemExit(
            f"expected every tool to report {version}; lines without it: {stale}"
        )


FRAMEWORKS = "/System/Library/Frameworks"
# Opens a system framework by its relative path, which works only through that rpath.
FRAMEWORK_PROBE = '''#import "Basic";
#import "POSIX";

probe :: () {
    handle := dlopen("CoreFoundation.framework/CoreFoundation", RTLD_NOW);
    print("framework %\\n", ifx handle then "opened" else "missing");
}

main :: () { probe(); }
'''


def rpaths(load_commands: str) -> list[str]:
    """The rpaths in the output of `otool -l`."""
    found, in_rpath = [], False
    for line in map(str.strip, load_commands.splitlines()):
        if line.startswith("cmd "):
            in_rpath = line == "cmd LC_RPATH"
        elif in_rpath and line.startswith("path "):
            found.append(line.removeprefix("path ").split(" (offset")[0])
    return found


def frameworks(bin_dir: Path) -> None:
    """On macOS, a program opens a framework by its relative path when built, interpreted and in `#run`, and every
    tool that runs compile-time code records the rpath that makes it work."""
    if platform.system() != "Darwin":
        return
    for tool in ("jaic", "jacket", "jailsp", "jailint"):
        binary = bin_dir / exe(tool)
        if binary.exists() and FRAMEWORKS not in rpaths(need(run(["otool", "-l", binary]), "otool")):
            raise SystemExit(f"{tool} records no rpath {FRAMEWORKS}")
    with tempfile.TemporaryDirectory(prefix="smoke-framework-") as work:
        work = Path(work)
        (work / "probe.jai").write_text(FRAMEWORK_PROBE, encoding="utf-8")
        (work / "at_run.jai").write_text('#load "probe.jai";\n#run,host probe();\n', encoding="utf-8")
        jaic = bin_dir / exe("jaic")
        need(run([jaic, "probe.jai", "-exe", "built"], cwd=work), "jaic probe.jai")
        ways = {"built": [work / "built"], "-interp": [jaic, "probe.jai", "-interp"],
                "#run": [jaic, "at_run.jai", "-check", "-quiet"]}
        for way, command in ways.items():
            said = need(run(command, cwd=work), f"opening a framework ({way})")
            if "framework opened" not in said:
                raise SystemExit(f"opening a framework ({way}) printed {said!r}")
    print("framework by relative path: ok")


def project(bin_dir: Path) -> None:
    """New project, build, run, and a hover from the language server in the same install."""
    jacket = bin_dir / exe("jacket")
    with tempfile.TemporaryDirectory(prefix="smoke-") as work:
        work = Path(work)
        if jacket.exists():
            need(run([jacket, "new", "smoke"], cwd=work), "jacket new")
            app = work / "smoke"
            need(run([jacket, "build"], cwd=app), "jacket build")
            # The template names the program after the project; `jacket build` writes it to
            # target/out/<platform>/<profile>/.
            built = need(
                run([app / "target" / "out" / "host" / "debug" / exe("smoke")], cwd=app),
                "the program `jacket build` made",
            )
            if "Hello from smoke!" not in built:
                raise SystemExit(f"the built program printed {built!r}")
            out = need(run([jacket, "run"], cwd=app), "jacket run")
        else:
            app = work / "smoke"
            app.mkdir()
            (app / "main.jai").write_text(
                '#import "Basic";\n\nmain :: () {\n    print("Hello from smoke!\\n");\n}\n', encoding="utf-8"
            )
            need(run([bin_dir / exe("jaic"), "main.jai"], cwd=app), "jaic main.jai")
            out = need(run([app / exe("main")], cwd=app), "the built program")
        if "Hello from smoke!" not in out:
            raise SystemExit(f"the program printed {out!r}")
        print("new, build, run: ok")
        hover(bin_dir / exe("jailsp"), app / "main.jai", None)
    frameworks(bin_dir)
    backend(bin_dir)


def notice_names(recipe: str) -> list[str]:
    """The files a recipe's built library carries its licences and notices in, as `jacket dep fill` names them.

    >>> notice_names("lz4")
    ['lib-LICENSE']
    """
    data = tomllib.loads((recipe_tests.RECIPES / f"{recipe}.toml").read_text(encoding="utf-8"))
    source = data["source"]
    names = [path.replace("/", "-") for path in source.get("license", [])]
    crates = data.get("build", {}).get("prebuilt", {}).get("cargo-lock")
    return (names + (["THIRD-PARTY-NOTICES.txt"] if source.get("notices") else [])
            + (["THIRD-PARTY-RUST.txt"] if crates else []))


def module_name(recipe: str) -> str:
    return tomllib.loads((recipe_tests.RECIPES / f"{recipe}.toml").read_text(encoding="utf-8"))["module"]


def missing_notices(bin_dir: Path, platform_dir: str) -> list[str]:
    """The shipped libraries' licence and notice files that are absent or empty. A library of the system is in the
    folders of its own platforms, whatever platform the archive is for."""
    found = []
    for recipe in recipe_tests.names():
        if not recipe_tests.load(recipe).tested_on(platform_dir.split("-")[0]):
            continue
        below = Path("Extensions", "Bindings", module_name(recipe))
        folders = [bin_dir / "bindings" / platform_dir / below]
        if recipe_tests.load(recipe).of_system:
            folders = sorted((bin_dir / "bindings").glob(f"*/{below.as_posix()}")) or folders
        for folder in folders:
            for name in ["module.jai", *notice_names(recipe)]:
                path = folder / name
                if not path.is_file() or not path.stat().st_size:
                    found.append(str(path.relative_to(bin_dir)))
    return found


def missing_licences(root: Path) -> list[str]:
    """The licence files of an archive's own tools that are absent or empty."""
    names = [f"licenses/{name}" for name in toolchain_notices.names()] + ["playground/THIRD_PARTY_RUST.txt"]
    return [name for name in names if not (root / name).is_file() or not (root / name).stat().st_size]


def offline_environment(folder: Path) -> dict[str, str]:
    """An environment where jacket can reach no generator, cache or network."""
    cache = folder / "cache"
    dead = "http://127.0.0.1:9"
    environment = dict(os.environ, JACKET_BINDGEN=str(folder / "no-generator"), XDG_CACHE_HOME=str(cache),
                       LOCALAPPDATA=str(cache), HTTP_PROXY=dead, HTTPS_PROXY=dead, http_proxy=dead,
                       https_proxy=dead, ALL_PROXY=dead)
    for name in ("JACKET_RECIPES", "NO_PROXY", "no_proxy"):
        environment.pop(name, None)
    return environment


# Targets a release fills no bindings for (`targets` in crates/jacket/src/recipe/target.rs): a program for one needs the
# generator. recipes.yml checks the declarations of system libraries for them.
NOT_RELEASED = ("i686-", "s390x-", "x86_64-pc-windows-gnu")


class Released(recipe_tests.Recipe):
    """A recipe as a release has it: checked for the targets the release holds its bindings for."""

    @property
    def targets(self) -> list[str]:
        return [target for target in super().targets if not target.startswith(NOT_RELEASED)]


def released(recipe: recipe_tests.Recipe) -> Released:
    """`recipe` as a release has it.

    >>> [target for target in released(recipe_tests.load("curl")).targets if target.startswith("i686")]
    []
    """
    return Released(**vars(recipe))


def shipped(bin_dir: Path) -> None:
    """Every library `bin_dir` ships built is complete and usable as a user with nothing else gets it."""
    bin_dir = bin_dir.resolve()
    absent = missing_notices(bin_dir, platform_name())
    if absent:
        raise SystemExit("the archive lacks: " + ", ".join(absent))
    jacket = bin_dir / exe("jacket")
    with tempfile.TemporaryDirectory(prefix="shipped-") as work:
        work = Path(work)
        environment = offline_environment(work)
        project = work / "project"
        project.mkdir()
        (project / "jacket.toml").write_text("", encoding="utf-8")
        need(run(["git", "init", "-q", project]), "git init")
        for recipe in recipe_tests.names():
            if not recipe_tests.load(recipe).tested_on(recipe_tests.HOST):
                print(f"{recipe}: does not build for {recipe_tests.HOST}", flush=True)
                continue
            for program in recipe_tests.programs(recipe):
                try:
                    recipe_tests.test_program(jacket, project, environment, released(recipe_tests.load(recipe)), program,
                                              synced="shipped")
                except recipe_tests.Failed as error:
                    raise SystemExit(str(error)) from None
                print(f"{program.name}: ok", flush=True)


def shipped_libclang(root: Path) -> list[str]:
    """The files of an unpacked archive that are a libclang, which no archive holds.

    >>> with tempfile.TemporaryDirectory() as work:
    ...     _ = [(Path(work) / name).write_bytes(b"") for name in ("libclang.so", "libclang_rt.a")]
    ...     shipped_libclang(Path(work))
    ['libclang.so']
    """
    return sorted(str(file.relative_to(root)) for file in root.rglob("*")
                  if re.match(r"libclang(-\d+)?\.(so|dylib|dll|lib)", file.name))


# Built by upstream and shipped as released, so it cannot be linked again here.
UPSTREAM_BUILT = ("wgpu_native.dll",)


def redistributable_imports(listing: str) -> list[str]:
    """The DLLs of the Visual C++ redistributable among what `llvm-readobj --coff-imports` lists. Windows itself
    has the universal C runtime (`api-ms-win-crt-*`), and not these.

    >>> redistributable_imports("Import {\\n  Name: VCRUNTIME140.dll\\n}\\nImport {\\n  Name: KERNEL32.dll\\n}\\n")
    ['VCRUNTIME140.dll']
    >>> redistributable_imports("  Name: api-ms-win-crt-heap-l1-1-0.dll\\n  Name: msvcp140_1.dll\\n")
    ['msvcp140_1.dll']
    """
    names = re.findall(r"^\s*Name: (\S+)", listing, re.M)
    return [name for name in names if re.match(r"(vcruntime|msvcp|concrt|vcomp)\d", name, re.I)]


def windows_runtime(root: Path) -> None:
    """No shipped program or DLL needs the Visual C++ redistributable."""
    readobj = Path(os.environ.get("LLVM_PREFIX", "")) / "bin" / "llvm-readobj.exe"
    if not readobj.is_file():
        raise SystemExit(f"{readobj} does not exist; set LLVM_PREFIX to the LLVM the release is built with")
    wrong = []
    for file in sorted([*root.rglob("*.exe"), *root.rglob("*.dll")]):
        listing = need(run([readobj, "--coff-imports", file]), f"reading the imports of {file.name}")
        if (found := redistributable_imports(listing)) and file.name not in UPSTREAM_BUILT:
            wrong.append(f"{file.relative_to(root)} imports {', '.join(found)}")
    if wrong:
        raise SystemExit("these need the Visual C++ redistributable:\n" + "\n".join(wrong))
    print("C runtime: inside every program and DLL built here")


def backend_install_name(root: Path) -> None:
    """The macOS backend library records a name relative to the program, not the folder it was built in."""
    library = root / "libjaic_backend.dylib"
    name = need(run(["otool", "-D", library]), "reading the backend's install name").split()[-1]
    if name != "@rpath/libjaic_backend.dylib":
        raise SystemExit(f"{library.name} records the install name {name}")


# Metal's declarations are written for every Apple target, and every platform's archive holds them all: the
# folder under `bindings/` and the triple it is for. Text only, so nothing of the folder is linked.
METAL_TARGETS = {
    "macos-arm64": "aarch64-apple-macosx",
    "macos-x64": "x86_64-apple-macosx",
    "ios-arm64": "aarch64-apple-ios",
    "ios-simulator-arm64": "aarch64-apple-ios-simulator",
    "ios-simulator-x64": "x86_64-apple-ios-simulator",
}


METAL_FILES = ("module.jai", "declarations.jai", "LICENSE.txt")


def missing_metal(root: Path) -> list[str]:
    """The files of Metal's declarations and metal-cpp's licence that an archive lacks or holds empty."""
    found = []
    for folder in METAL_TARGETS:
        for name in METAL_FILES:
            path = root / "bindings" / folder / "Extensions/Bindings/Metal" / name
            if not path.is_file() or not path.stat().st_size:
                found.append(path.relative_to(root).as_posix())
    return found


def metal_bindings(root: Path, work: Path) -> None:
    """Every archive holds Metal's declarations for each Apple target, and its `jaic` checks an import of them."""
    if absent := missing_metal(root):
        raise SystemExit("the archive lacks: " + ", ".join(absent))
    program = work / "metal.jai"
    program.write_text('#import "Extensions/Bindings/Metal";\nmain :: () {}\n', encoding="utf-8")
    for triple in METAL_TARGETS.values():
        need(run([root / exe("jaic"), program, "-check", "-no_dce", "-target", triple], cwd=work),
             f"checking an import of Metal for {triple}")
    print("Metal: declarations and licence for every Apple target")


def archive(path: Path) -> None:
    """The checks of a release archive that no earlier step made: it unpacks, and what is inside works."""
    with tempfile.TemporaryDirectory(prefix="archive-") as work:
        root = unpack(path.resolve(), Path(work) / "unpacked")
        absent = missing_licences(root)
        if absent:
            raise SystemExit("the archive lacks: " + ", ".join(absent))
        if found := shipped_libclang(root):
            raise SystemExit("the archive ships a libclang: " + ", ".join(found))
        metal_bindings(root, Path(work))
        if platform.system() == "Windows":
            windows_runtime(root)
        elif platform.system() == "Darwin":
            backend_install_name(root)
        project(root)
        shipped(root)


def backend(bin_dir: Path) -> None:
    """Code generation is a library beside `jaic` (crates/jaic-backend/src/lib.rs): only a build opens it.

    `-timings_raw` prints a `load backend` phase when the library was opened. `-check` and `-interp` must
    not print one, and must still work with the library missing; an LLVM build must print one, and
    fails with a message naming the library when it is missing. Where an unoptimized build uses
    Cranelift, which is in `jaic`, it works with the library missing.
    """
    jaic = bin_dir / exe("jaic")
    home = jaic.resolve().parent
    if not [*home.glob("libjaic_backend.*"), *home.glob("jaic_backend.dll")]:
        # Releases before the split link LLVM into jaic, so there is nothing to check.
        print("backend: built into jaic: skipped")
        return
    with tempfile.TemporaryDirectory(prefix="backend-") as work:
        work = Path(work)
        (work / "hello.jai").write_text(
            '#import "Basic";\nmain :: () { print("Hello from the backend!\\n"); }\n', encoding="utf-8"
        )
        for flag in ("-check", "-interp"):
            result = run([jaic, "hello.jai", flag, "-timings_raw"], cwd=work)
            if result.returncode or "load backend" in result.stderr:
                raise SystemExit(
                    f"jaic {flag} must run without the backend ({result.returncode}):\n{result.stderr}"
                )
        missing = dict(os.environ, JAIC_BACKEND=str(work / "no-such-backend"))
        for flag in ("-check", "-interp"):
            need(
                run([jaic, "hello.jai", flag], cwd=work, env=missing),
                f"jaic {flag} with the backend missing",
            )
        # Hosts Cranelift does not cover (such as arm64 Windows) build unoptimized code with LLVM,
        # so ask jaic which backend an unoptimized build takes here.
        probe = run(
            [jaic, "hello.jai", "-exe", "probe", "-verbose"],
            cwd=work,
        )
        backend = next(
            (line.split(None, 2)[1:] for line in probe.stderr.splitlines() if line.split()[:1] == ["backend"]),
            None,
        )
        if probe.returncode or not backend:
            raise SystemExit(
                f"an unoptimized build must name its backend ({probe.returncode}):\n{probe.stderr}"
            )
        if backend[0] == "cranelift":
            need(
                run([jaic, "hello.jai", "-exe", "cranelift"], cwd=work, env=missing),
                "an unoptimized build with the backend missing",
            )
        else:
            print(f"backend: unoptimized builds here use {' '.join(backend)}: Cranelift check skipped")
        result = run(
            [jaic, "hello.jai", "-backend", "llvm", "-exe", "gone"], cwd=work, env=missing
        )
        if result.returncode == 0 or "code generation library" not in result.stderr:
            raise SystemExit(
                f"a build without the backend must say so ({result.returncode}):\n{result.stderr}"
            )
        result = run(
            [jaic, "hello.jai", "-backend", "llvm", "-exe", "hello", "-timings_raw"], cwd=work
        )
        if result.returncode or "jaic-timing: load backend" not in result.stderr:
            raise SystemExit(
                f"a build must open the backend ({result.returncode}):\n{result.stderr}"
            )
        out = need(run([work / exe("hello")], cwd=work), "the built program")
        if "Hello from the backend!" not in out:
            raise SystemExit(f"the built program printed {out!r}")
        print("backend: opened by a build only: ok")


C_HEADER = "int add(int a, int b);\n"
C_SOURCE = '#include "add.h"\n#if defined(_WIN32)\n__declspec(dllexport)\n#endif\nint add(int a, int b) { return a + b; }\n'
# Issue 26's program: a C++ class, no language option.
CPP_HEADER = "#if defined(_WIN32)\n#define DEMO_EXPORT __declspec(dllexport)\n#else\n#define DEMO_EXPORT\n#endif\nclass Demo {\npublic:\n    DEMO_EXPORT int add(int a, int b);\n};\n"
CPP_SOURCE = '#include "add.h"\nint Demo::add(int a, int b) { return a + b; }\n'
BUILD = """main :: () {
    options: B.Generate_Bindings_Options;
    array_add(*options.source_files, "add.h");
    array_add(*options.libraries, .{ filename = "libadd" });
    array_add(*options.library_search_paths, #filepath);
    EXTRA
    ok := B.generate_bindings(options, "add.jai", log_results = true);
    if !ok exit(1);
}

#import "Basic";
#import "System";
B :: #import "Bindings_Generator";
"""


def bindings(bin_dir: Path) -> None:
    """`generate_bindings` needs the helper library, libclang and a compiler, all found from the install.

    A C header must produce a binding for `add` (the helper library and libclang loaded and
    parsed it). Issue 26's C++ class, with no language option, must be parsed as C++ and bind
    `Demo::add` by its mangled name. An explicit `-x c` keeps a header C: the same class then
    fails with libclang's own error.
    """
    jaic = bin_dir / exe("jaic")
    shared = {"Darwin": "dylib", "Windows": "dll"}.get(platform.system(), "so")
    flag = "-dynamiclib" if platform.system() == "Darwin" else "-shared"

    # The generator loads the machine's libclang. Where the LLVM jaic was built with has none (macOS x64), the
    # one of the environment the release's generator is built in stands for it.
    environment = dict(os.environ)
    if sdk := environment.get("DEVELOPER_TOOLS_LLVM_PREFIX"):
        environment = {k: v for k, v in environment.items() if not k.startswith("LLVM_SYS_")} | {"LLVM_PREFIX": sdk}

    def generate(work: Path, extra: str = "", env: dict | None = None) -> subprocess.CompletedProcess:
        (work / "build.jai").write_text(BUILD.replace("EXTRA", extra), encoding="utf-8")
        (work / "add.jai").unlink(missing_ok=True)
        return run([jaic, "-interp", "build.jai"], cwd=work, env=env or environment)

    with tempfile.TemporaryDirectory(prefix="bindings-") as work:
        work = Path(work)
        (work / "add.c").write_text(C_SOURCE, encoding="utf-8")
        (work / "add.h").write_text(C_HEADER, encoding="utf-8")
        need(run(["clang", flag, "-o", f"libadd.{shared}", "add.c"], cwd=work), "building the C library")
        need(generate(work), "generate_bindings on a C header")
        generated = (work / "add.jai").read_text(encoding="utf-8")
        if "add :: " not in generated or "#cpp_method" in generated:
            raise SystemExit(f"add.jai is not the C binding of `add`:\n{generated}")
        print("generate_bindings, C header: ok")

        (work / "add.cpp").write_text(CPP_SOURCE, encoding="utf-8")
        (work / "add.h").write_text(CPP_HEADER, encoding="utf-8")
        need(run(["clang++", flag, "-o", f"libadd.{shared}", "add.cpp"], cwd=work), "building the C++ library")
        need(generate(work), "generate_bindings on the issue's C++ class")
        generated = (work / "add.jai").read_text(encoding="utf-8")
        if "Demo :: struct" not in generated:
            raise SystemExit(f"add.jai has no Demo struct:\n{generated}")
        symbol = "?add@Demo@@QEAAHHH@Z" if platform.system() == "Windows" else "_ZN4Demo3addEii"
        if symbol not in generated:
            raise SystemExit(f"add.jai does not bind Demo::add:\n{generated}")
        (work / "consumer.jai").write_text(
            '#import "Basic";\n#load "add.jai";\n'
            'main :: () { object: Demo; assert(Demo.add(*object, 18, 24) == 42); }\n', encoding="utf-8")
        need(run([jaic, "consumer.jai", "-interp"], cwd=work), "calling the bound C++ method in the interpreter")
        consumer = work / exe("consumer")
        need(run([jaic, "consumer.jai", "-O2", "-exe", consumer], cwd=work), "building the C++ method consumer")
        need(run([consumer], cwd=work), "calling the bound C++ method natively")
        print("generate_bindings, C++ class: native mangled symbol and interpreter/native calls: ok")

        result = generate(work, 'array_add(*options.extra_clang_arguments, "-x", "c");')
        text = result.stdout + result.stderr
        if result.returncode == 0 or "unknown type name 'class'" not in text:
            raise SystemExit(f"an explicit -x c must keep the header C ({result.returncode}):\n{text}")
        print("generate_bindings, explicit -x c: stays C")

        empty = work / "no-llvm"
        (empty / "bin").mkdir(parents=True)
        without = {k: v for k, v in environment.items() if not k.startswith("LLVM_SYS_")} | {"LLVM_PREFIX": str(empty)}

        def refused(result: subprocess.CompletedProcess, what: str) -> None:
            text = result.stdout + result.stderr
            if result.returncode == 0 or "libclang of LLVM 21 or newer" not in text:
                raise SystemExit(f"without libclang, {what} must say what to install ({result.returncode}):\n{text}")

        refused(generate(work, env=without), "generate_bindings under -interp")

        # The same from a built program, which loads the helper itself.
        (work / "add.c").write_text(C_SOURCE, encoding="utf-8")
        (work / "add.h").write_text(C_HEADER, encoding="utf-8")
        (work / "build.jai").write_text(BUILD.replace("EXTRA", ""), encoding="utf-8")
        program = work / exe("generate")
        need(run([jaic, "build.jai", "-exe", program], cwd=work, env=environment), "building a program that binds")
        (work / "add.jai").unlink(missing_ok=True)
        need(run([program], cwd=work, env=environment), "generate_bindings from a built program")
        if "add :: " not in (work / "add.jai").read_text(encoding="utf-8"):
            raise SystemExit("the built program wrote no binding of `add`")
        refused(run([program], cwd=work, env=without), "a built program")
        print("generate_bindings, built program and -interp, with libclang and without: ok")

        # The compiled generator of the archive, which jacket hands a request file.
        generator = bin_dir / exe("jaibindgen")
        if generator.is_file():
            need(run([generator, "--help"], env=without), "jaibindgen --help without libclang")
            (work / "request.json").write_text('{"os": "%s"}' % {"Darwin": "macos"}.get(
                platform.system(), platform.system().lower()), encoding="utf-8")
            refused(run([generator, "request.json"], cwd=work, env=without), "jaibindgen")
            with_it = run([generator, "request.json"], cwd=work, env=environment)
            if "libclang of LLVM" in with_it.stdout + with_it.stderr:
                raise SystemExit(f"jaibindgen did not take the named libclang:\n{with_it.stdout}{with_it.stderr}")
            print("jaibindgen, with libclang and without: ok")


def hover(jailsp: Path, source: Path, env) -> None:
    text = source.read_text(encoding="utf-8")
    line = next(i for i, row in enumerate(text.splitlines()) if row.startswith("main"))
    client = Lsp(jailsp, source.parent, env)
    try:
        client.request(
            "initialize",
            {
                "processId": None,
                "rootUri": source.parent.resolve().as_uri(),
                "capabilities": {},
            },
            60,
        )
        client.notify("initialized", {})
        uri = source.resolve().as_uri()
        client.notify(
            "textDocument/didOpen",
            {
                "textDocument": {
                    "uri": uri,
                    "languageId": "jai",
                    "version": 1,
                    "text": text,
                }
            },
        )
        # The server answers once the document is analysed; ask a few times.
        answer = None
        for _ in range(10):
            answer = client.request(
                "textDocument/hover",
                {
                    "textDocument": {"uri": uri},
                    "position": {"line": line, "character": 1},
                },
                60,
            )
            if answer:
                break
            time.sleep(1)
        if not answer or not answer.get("contents"):
            raise SystemExit(f"jailsp gave no hover for `main` in {source}")
        print(f"jailsp initialize + hover: ok ({json.dumps(answer['contents'])[:80]})")
    finally:
        client.close()


def vsix(tag: str, dest: Path) -> Path:
    """The release's VSIX: the checksum matches, the version is the tag's or the editor's, the bundle is there."""
    path = verified(tag, "jacket-vscode-*.vsix", dest)
    editor_version = re.fullmatch(r"jacket-vscode-(.+)\.vsix", path.name).group(1)
    with zipfile.ZipFile(path) as z:
        package = json.loads(z.read("extension/package.json"))
        manifest = json.loads(z.read("extension/toolchain-manifest.json"))
        names = z.namelist()
    if package["version"] != editor_version:
        raise SystemExit(f"{path.name}: package.json says {package['version']}")
    for needed in (
        "extension/syntaxes/jai.tmLanguage.json",
        "extension/language-configuration.json",
        "extension/dist/extension.cjs",
    ):
        if needed not in names:
            raise SystemExit(f"{path.name} has no {needed}")
    sums = parse_sums((dest / "SHA256SUMS").read_text(encoding="utf-8"))
    archives = [
        name
        for name in sums
        if re.fullmatch(
            r"jacket-(macos|linux|windows)-(x64|arm64)\.(tar\.gz|zip)", name
        )
    ]
    expected = {name: sums[name] for name in archives}
    if manifest["sha256"] != expected:
        raise SystemExit(f"{path.name} pins {manifest['sha256']} but the release has {expected}")
    print(
        f"{path.name}: version {editor_version}, bundle ok, {len(archives)}/{len(archives)} archive checksums pinned"
    )
    return path


def vsix_store(tag: str, dest: Path) -> None:
    """The VSIX at Open VSX for the same editor version carries the same package.json version."""
    path = vsix(tag, dest)
    editor_version = re.fullmatch(r"jacket-vscode-(.+)\.vsix", path.name).group(1)
    meta = json.loads(http_fetch(f"{OPEN_VSX}/{editor_version}", timeout=60))
    if meta.get("version") != editor_version:
        raise SystemExit(
            f"Open VSX reports version {meta.get('version')}, expected {editor_version}"
        )
    download_url = meta["files"]["download"]
    fetched = dest / "open-vsx.vsix"
    fetched.write_bytes(http_fetch(download_url))
    with zipfile.ZipFile(fetched) as z:
        version = json.loads(z.read("extension/package.json"))["version"]
    if version != editor_version:
        raise SystemExit(
            f"the Open VSX package.json says {version}, expected {editor_version}"
        )
    same = sha256_file(fetched) == sha256_file(path)
    print(
        f"Open VSX {editor_version}: package.json ok; identical to the release asset: {same}"
    )


def run_published(jobs: list[dict]) -> bool:
    """Whether the jobs of a release run include a `publish` that succeeded: a forced tag update
    or a tag that is not the current version succeeds with `publish` skipped."""
    return any(
        job.get("name") == "publish" and job.get("conclusion") == "success"
        for job in jobs
    )


def release_published(run_id: str) -> bool:
    """`run_published` for the jobs of the release workflow run `run_id`."""
    out = subprocess.run(
        [
            "gh",
            "api",
            "--paginate",
            "--jq",
            ".jobs[] | {name, conclusion}",
            f"repos/matteopolak/jacket/actions/runs/{run_id}/jobs?per_page=100",
        ],
        check=True,
        capture_output=True,
        text=True, encoding="utf-8",
    ).stdout
    return run_published([json.loads(line) for line in out.splitlines() if line.strip()])


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    sub = parser.add_subparsers(dest="command", required=True)
    for name in ("fetch", "vsix", "vsix-store"):
        p = sub.add_parser(name)
        p.add_argument("--tag", required=True)
        p.add_argument("--dest", type=Path, required=True)
    for name in ("project", "bindings", "backend", "shipped"):
        p = sub.add_parser(name)
        p.add_argument("--bin", type=Path, required=True)
    p = sub.add_parser("archive")
    p.add_argument("--archive", type=Path, required=True)
    p = sub.add_parser("published")
    p.add_argument("--run", required=True)
    p = sub.add_parser("version")
    p.add_argument("--tag", required=True)
    p.add_argument("--bin", type=Path, required=True)
    args = parser.parse_args()
    if args.command == "fetch":
        print(fetch(args.tag, args.dest))
    elif args.command == "project":
        project(args.bin)
    elif args.command == "bindings":
        bindings(args.bin)
    elif args.command == "shipped":
        shipped(args.bin)
    elif args.command == "archive":
        archive(args.archive)
    elif args.command == "backend":
        backend(args.bin)
    elif args.command == "published":
        print(f"published={str(release_published(args.run)).lower()}")
    elif args.command == "vsix":
        vsix(args.tag, args.dest)
    elif args.command == "vsix-store":
        vsix_store(args.tag, args.dest)
    else:
        check_versions(args.tag, args.bin)
    return 0


if __name__ == "__main__":
    sys.exit(main())
