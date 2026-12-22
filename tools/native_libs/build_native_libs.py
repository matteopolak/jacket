#!/usr/bin/env python3
"""Build the third-party C libraries the stdlib binds (stb_image, ...) from pinned sources.

Output: target/native-libs/<os>-<arch>/ (see tools/repo_output.py), which `jaic` searches for `#system_library` /
`#library` names: lib<name>.a and lib<name>.<dylib|so> on macOS
and Linux, <name>.lib and <name>.dll on Windows (built with Clang for the MSVC toolchain).
`--platform windows-<cpu>-mingw` cross-builds lib<name>.a for `jaic -os windows` (MinGW-w64
or llvm-mingw on the build host; `jaic` links from that folder for a MinGW target).
`--platform linux-<x86|arm|s390x|ppc64>` does the same with Debian's `gcc-<cpu>-linux-gnu`, and
`--platform wasm-<wasm32|wasm64>` with the pinned Clang, for the libraries whose manifest entry has
a `wasm` section.

The stdlib binds libraries that no system ships: stb, pl_mpeg, lz4, meshoptimizer, FreeType, HarfBuzz, Dear ImGui, MojoShader, mbedTLS, SDL3, xxHash, mimalloc, rpmalloc 2 and a few of our own. This script builds them from pinned, hash-checked sources into `target/native-libs/<os>-<arch>/`. Release archives ship the libraries for their platform, with licences under `licenses/<source>/`. SDL3 needs CMake 3.24 or newer (its consumer check uses `$<LINK_LIBRARY:...>`); the build stops before it starts, naming the CMake it found, when the one on `PATH` is older, as on Ubuntu 22.04.

The pins and build recipes of the libraries are in `tools/bindings/sources.json`, the one file that pins every upstream source. The generated bindings read the headers of these libraries too, so each library's source is listed there with the other header sources, and `tools/bindings/sources.py update` moves a pin as it moves any other. Scripts read the file through `tools/toolkit/upstream.py`.

## Building the libraries

```sh
python3 tools/native_libs/build_native_libs.py                  # all
python3 tools/native_libs/build_native_libs.py stb_image        # one
python3 tools/native_libs/build_native_libs.py --platform windows-arm64
python3 tools/native_libs/build_native_libs.py --missing        # only what is missing from the output folder
python3 tools/native_libs/build_native_libs.py mbedtls --platform linux-s390x
```
Building needs `cc`, `c++` and `ar` on macOS and Linux, and `clang`, `llvm-lib` and `llvm-nm` on Windows. The first build needs network access.

`--platform wasm-wasm32` and `--platform wasm-wasm64` build static archives with the pinned LLVM's `clang` and `llvm-ar`, on any host, for the libraries whose entry in `sources.json` has a `wasm` section (FreeType and HarfBuzz). A wasm build has no C library headers: it compiles freestanding against `tools/native_libs/wasm/`, whose C functions jaic's wasm runtime (`stdlib/internal/wasi-runtime`) defines, plus the `defines` and `units` of the `wasm` section. A C++ library names `cxx` in the section's `include`: those headers are the small part of the C and C++ standard libraries HarfBuzz uses, with the few C functions the runtime lacks (`snprintf`, `strchr`, `hypot`) defined inline. Setjmp and longjmp become WebAssembly exceptions (C libraries), so a library that uses them adds `sjlj.c` as a unit.

Every checkout has its own `target/native-libs/<os>-<arch>/`, which `jaic` links from. Each finished library is also kept once in the main checkout's `target/native-libs-store/<os>-<arch>/<library>/<key>/`, where the key hashes everything the library is built from (its manifest entry, pinned sources, local sources and build scripts). The checkout's folder holds hard links into the store. Checkouts at different revisions therefore build side by side without overwriting one another, and a revision built once is reused by every checkout. Downloaded sources are shared in the main checkout's `target/native-libs/sources/`.

After switching revisions, run `build_native_libs.py --missing`: it relinks a library from the store when a build for these sources exists and builds it otherwise. Downloaded libraries (wgpu-native) are completed the same way: the pinned release is downloaded once into the store, keyed by its pin, and hard-linked into each checkout. The final `checked: all N files` count includes them. `dev.py build` runs it with `--missing`, and the pre-push check names this command when a library is absent. `jaic` itself does not check.

## Where jaic looks

`jaic` searches `target/native-libs/<os>-<arch>/` when it resolves a library name, for foreign calls under `-interp` and when linking. `JAIC_NATIVE_LIBS` replaces that directory. Each folder it lists must exist. One that does not is an error before the program runs.

A build for another target links `lib<name>.a` from that target's own folder: `windows-x64-mingw`, `linux-arm64` and the like, and `wasm-wasm32` or `wasm-wasm64` for WebAssembly, by memory width. Nothing from the host's folder is linked into it.

The stb libraries in `target/production-bindings/native` (built by `tools/binding_providers/build_dependencies.py`) use the same `code` strings from the `libraries` of `sources.json`. Both directories export the same symbols, such as `jai_stbiw_free`.

## Not built here

Some libraries are the OS's or the user's to install, so they are not shipped: SDL2 on most platforms, libcurl, Vulkan, GL/EGL, Metal and Apple frameworks, X11, ALSA and Windows system libraries. wgpu-native is downloaded, not built (`tools/bindings/fetch_wgpu_native.py`).

One source is used by tests only and is never built or shipped: the `meow_hash` header that `stdlib/meow_hash/tests/native/c-check.cpp` includes. Fetch it before the portable check (`build_portable.py meow --verify-native`):

```sh
python3 tools/native_libs/build_native_libs.py --fetch meow_hash
```
They land in `target/native-libs/sources/<name>/<revision>/`. The checks call `source_dir(name)`, which stops with this command when the header is missing or its hash differs.

## `@native` notes

Every library the stdlib binds that `sources.json` does not build says who provides it, with a note on the line that binds it:

```jai,ignore
libm :: #library,system "m"; @native(external)
native_runtime :: #library "crash-native/platform_io_windows_crash"; @native(runtime,windows)
```
The form is `@native(<kind>[,<os>...])`. The OS names limit which archives the note applies to. A library that `sources.json` builds needs no note.

| Kind | Meaning |
| --- | --- |
| `embedded` | compiled into `jaic` |
| `fetched` | pinned, checksum-verified download (wgpu-native) |
| `runtime` | C built into `stdlib/` while packaging |
| `packaged` | built by a script that places several files |
| `developer` | built by the developer checks next to their sources |
| `external` | the OS's, the SDK's or the user's |

`tools/ci/check_native_libs.py` requires every `#library`, `#system_library` and `#foreign_library` name under `stdlib/` to be built or to carry a note. Notes of one name must agree. Files written by generators get their notes from the generator (`tools/native_libs/provided_libs.py`). Never add one by hand. The recipe for a `fetched`, `runtime` or `packaged` library is its entry in `RECIPES` there. `package_native_libs.py --dry-run` prints the commands.

The Windows crash provider (`tools/stdlib/build_platform_io_runtime.py`) writes its DLL and `.lib` static library (`--import-library` writes the DLL's import library as that `.lib` instead; MinGW cross builds need it), and `.exp` linker metadata under `stdlib/internal/runtime/crash-native/`. That directory ignores these generated outputs, so building the provider leaves the source checkout clean. Keep new provider output suffixes in its local `.gitignore`.
"""
from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.request  # noqa: F401  (the tests patch urlopen through this module)
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.download import fetch as fetch_pinned, pinned_archive

from repo_output import host_platform, output_dir as repo_output_dir, shared_output_dir
from toolkit.hashing import sha256_bytes, sha256_file
from toolkit.platforms import LINUX_CROSS_PREFIXES, MINGW_PREFIXES, WASM_TARGETS, WINDOWS_TRIPLES
from toolkit import llvm, upstream
from toolkit.repo import ROOT

# Platforms that get static archives only, from `<prefix>-gcc` and `<prefix>-ar`.
CROSS_PREFIXES = {**MINGW_PREFIXES, **LINUX_CROSS_PREFIXES}


# The C library and setjmp support (sjlj.c) a wasm build of a library compiles against, with no
# system headers: see tools/native_libs/build_native_libs.py.
WASM_SUPPORT = Path(__file__).resolve().parent / 'wasm'
# Clang flags of every wasm unit. A library's exceptions and setjmp become WebAssembly exception
# handling in the encoding every runtime jaic's wasm output targets runs (Node 24 and current
# browsers), pinned so a newer Clang does not pick another (docs/targets/wasm-target.md).
WASM_CFLAGS = ['-ffreestanding', '-nostdlibinc', '-mexception-handling',
               '-mllvm', '-wasm-enable-sjlj', '-mllvm', '-wasm-use-legacy-eh=true']


def is_cross_platform(plat: str) -> bool:
    """Whether `plat` is built by a cross compiler, whatever the host."""
    return plat in CROSS_PREFIXES or plat in WASM_TARGETS

MANIFEST = upstream.MANIFEST


def load_manifest() -> dict:
    """The sources (as pins) and libraries of `MANIFEST`, `tools/bindings/sources.json`."""
    return upstream.load(MANIFEST)


def output_dir(plat: str | None = None) -> Path:
    """This checkout's built libraries for `plat`: the folder `jaic` links from. Each checkout has its own,
    filled from the shared store (`store_dir`), so checkouts at other revisions never overwrite one another."""
    return repo_output_dir('native-libs', plat or host_platform())


def sources_dir() -> Path:
    """Where downloaded sources are kept, shared by every checkout (they are pinned by hash)."""
    return shared_output_dir('native-libs', 'sources')


def store_dir(plat: str, name: str, key: str) -> Path:
    """The finished build of library `name` for `plat` from the inputs hashed to `key` (`library_key`). It is
    never changed once built, and the main checkout's `target/` holds one for every key, so checkouts at
    different revisions share builds and each finds its own."""
    return shared_output_dir('native-libs-store', plat, name, key)


COMPLETE = '.complete'


def link_store(store: Path, out: Path) -> None:
    """Put the files of the finished build `store` into `out`, as hard links where the disk allows."""
    for path in sorted(store.rglob('*')):
        if not path.is_file() or path.name == COMPLETE:
            continue
        target = out / path.relative_to(store)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.unlink(missing_ok=True)
        try:
            target.hardlink_to(path)
        except OSError:
            shutil.copy2(path, target)


def static_name(name: str, plat: str) -> str:
    return f'{name}.lib' if plat.startswith('windows') and plat not in MINGW_PREFIXES else f'lib{name}.a'


def wanted(lib: dict, plat: str) -> bool:
    """Whether `lib` is built (or, for a `prebuilt` one, installed) for `plat`. A manifest entry
    may name the OSes it is for (`platforms`), exact platform directories it is not for
    (`except`) and, when it ships official binaries, the platforms it has them for. Only an entry
    with a `wasm` section (what its wasm build adds) is built for wasm."""
    if plat in WASM_TARGETS:
        return 'wasm' in lib
    if plat in LINUX_CROSS_PREFIXES and ('builder' in lib or 'prebuilt' in lib):
        return False  # these have their own build or official binaries for the CPUs they ship on
    if plat in lib.get('except', []):
        return False
    if 'prebuilt' in lib and plat not in lib['prebuilt']:
        return False
    return plat.split('-')[0] in lib.get('platforms', [plat.split('-')[0]])


# The scripts a `builder` library is built by, besides this one.
BUILDER_SCRIPTS = {
    'rpmalloc': Path(__file__).resolve().parent.parent / 'binding_providers' / 'build_rpmalloc.py',
    'sdl3': Path(__file__).resolve().parent.parent / 'bindings' / 'sdl3_native.py',
}
KEYS = '.keys'


def library_key(name: str, manifest: dict) -> str:
    """A hash of everything library `name` is built from: its manifest entry, its pinned source, the
    repository files of a `local` folder, and the build scripts. Worktrees share one output folder
    (tools/repo_output.py), so one at another revision must not take another's build for its own."""
    lib = manifest['libraries'][name]
    sources = sorted({*([lib['source']] if 'source' in lib else []),
                      *(p['source'] for p in lib.get('prebuilt', {}).values())})
    local = {}
    if 'local' in lib:
        folder = ROOT / lib['local']
        local = {path.relative_to(folder).as_posix(): sha256_file(path)
                 for path in sorted(folder.rglob('*')) if path.is_file()}
    scripts = [Path(__file__).resolve(), *([BUILDER_SCRIPTS[lib['builder']]] if 'builder' in lib else [])]
    record = {'library': lib, 'sources': {s: manifest['sources'].get(s) for s in sources}, 'local': local,
              'scripts': [sha256_file(script) for script in scripts]}
    if 'wasm' in lib:
        record['wasm'] = {path.relative_to(WASM_SUPPORT).as_posix(): sha256_file(path)
                          for path in sorted(WASM_SUPPORT.rglob('*')) if path.is_file() and '__pycache__' not in path.parts}
    return sha256_bytes(json.dumps(record, sort_keys=True).encode())


def fetched_libraries(plat: str) -> list[str]:
    """The libraries downloaded instead of built (`@native(fetched)` in tools/native_libs/provided_libs.py) that a
    release pins for `plat`."""
    from bindings import fetch_wgpu_native
    return ['wgpu_native'] if 'wgpu_native' in load_manifest()['sources'] and fetch_wgpu_native.pinned(plat) else []


def fetched_files(name: str, plat: str) -> list[str]:
    """Every file downloaded library `name` leaves for `plat`."""
    from bindings import fetch_wgpu_native
    return fetch_wgpu_native.files(plat)


def fetched_key(name: str, plat: str) -> str:
    """A hash of what downloaded library `name` is: its pin, the pinned headers it must match, and its script."""
    from bindings import fetch_wgpu_native
    manifest = load_manifest()
    record = {'pins': {n: manifest['sources'][n] for n in ('wgpu_native', 'webgpu_headers')}, 'platform': plat,
              'script': sha256_file(Path(fetch_wgpu_native.__file__))}
    return sha256_bytes(json.dumps(record, sort_keys=True).encode())


def fetch_library(name: str, plat: str, target: Path) -> None:
    """Download library `name` for `plat` into `target`."""
    from bindings import fetch_wgpu_native
    fetch_wgpu_native.fetch(plat, target)


def missing_fetched(plat: str) -> list[str]:
    """The downloaded libraries this checkout lacks for `plat`: a file is absent or it holds another pin's."""
    out = output_dir(plat)

    def stale(name: str) -> bool:
        key = out / KEYS / name
        return (any(not (out / file).is_file() for file in fetched_files(name, plat))
                or not key.is_file() or key.read_text(encoding="utf-8") != fetched_key(name, plat))

    return [name for name in fetched_libraries(plat) if stale(name)]


def complete_fetched(name: str, plat: str) -> None:
    """Link downloaded library `name` into this checkout from the shared store, downloading it there first when no
    checkout has (so the download is made once, as a build is)."""
    key = fetched_key(name, plat)
    store = store_dir(plat, name, key)
    if (store / COMPLETE).is_file():
        print(f'reused {name} from {store}')
    else:
        shutil.rmtree(store, ignore_errors=True)
        store.mkdir(parents=True)
        fetch_library(name, plat, store)
        (store / COMPLETE).write_text('', encoding='utf-8')
        print(f'fetched {name} -> {store}')
    out = output_dir(plat)
    out.mkdir(parents=True, exist_ok=True)
    link_store(store, out)
    (out / KEYS).mkdir(exist_ok=True)
    (out / KEYS / name).write_text(key, encoding="utf-8")


def record_key(name: str, out: Path) -> None:
    """Note in `out` what library `name` was just built from (`library_key`)."""
    keys = out / KEYS
    keys.mkdir(exist_ok=True)
    (keys / name).write_text(library_key(name, load_manifest()), encoding="utf-8")


def missing(plat: str | None = None) -> list[str]:
    """Libraries whose complete shipped package has not been built for `plat` from this checkout's
    sources: a file is absent, or the build was made from other sources (`library_key`)."""
    plat = plat or host_platform()
    out = output_dir(plat)
    manifest = load_manifest()

    def stale(name: str, lib: dict) -> bool:
        files = shipped_files({'libraries': {name: lib}, 'sources': manifest['sources']}, plat)
        if any(not (out / file).is_file() for file in files):
            return True
        key = out / KEYS / name
        return not key.is_file() or key.read_text(encoding="utf-8") != library_key(name, manifest)

    return sorted(name for name, lib in manifest['libraries'].items() if wanted(lib, plat) and stale(name, lib))


def download(url: str, digest: str) -> bytes:
    data = fetch_pinned(url)
    actual = sha256_bytes(data)
    if actual != digest:
        sys.exit(f'{url}: sha256 {actual}, expected {digest}')
    return data


def fetch(source: dict, cache: Path) -> Path:
    """Download one pinned source into the cache, verifying its hashes: single files from a
    GitHub revision (`files`), or a release archive (`archive`) unpacked whole."""
    base = cache / source['revision']
    archive = source.get('archive')
    if archive:
        done = base / '.sha256'
        if done.exists() and done.read_text(encoding="utf-8") == archive['sha256']:
            return base
        pinned_archive(archive['url'], archive['sha256'], archive['root'], base)
        done.write_text(archive['sha256'], encoding='utf-8')
        return base
    for rel, digest in source['files'].items():
        path = base / rel
        if path.exists() and sha256_file(path) == digest:
            continue
        url = f"https://raw.githubusercontent.com/{source['repository']}/{source['revision']}/{rel}"
        data = download(url, digest)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    return base


def prepare_xxhash_arm64_source(src: Path, tmp: Path) -> Path:
    """Audit-patched v0.7.0 build copy; __emulu is an x86/x64-only intrinsic.

    Keep upstream's portable multiplication on ARM64, without changing the pin,
    cached files, hash algorithm, CRT flags, or any other platform's build.
    """
    spec = load_manifest()['sources']['xxhash070']
    if spec['revision'] != 'v0.7.0':
        raise RuntimeError('xxhash070: source revision changed; review the ARM64 intrinsic guard patch')
    contents = {}
    for name, expected in spec['files'].items():
        data = (src / name).read_bytes()
        actual = sha256_bytes(data)
        if actual != expected:
            raise RuntimeError(f'xxhash070/{name}: sha256 {actual}, expected {expected}')
        contents[name] = data
    original = (b'#ifdef _MSC_VER\n#   include <intrin.h>\n'
                b"    /* MSVC doesn't do a good job with the mull detection. */\n"
                b'#   define XXH_mult32to64 __emulu\n')
    replacement = original.replace(b'#ifdef _MSC_VER',
                                  b'#if defined(_MSC_VER) && (defined(_M_IX86) || defined(_M_X64))')
    if contents['xxh3.h'].count(original) != 1:
        raise RuntimeError('xxhash070: unrecognized intrinsic guard; review the ARM64 source patch')
    contents['xxh3.h'] = contents['xxh3.h'].replace(original, replacement)
    staged = tmp / 'xxhash070-arm64'
    staged.mkdir()
    for name, data in contents.items():
        (staged / name).write_bytes(data)
    return staged


def prepare_mbedtls_pkparse(src: Path, tmp: Path) -> Path:
    """Build copy of mbedTLS's pkparse.c that reads explicit-parameter NIST curves.

    A key or certificate may spell out its curve (OpenSSL and LibreSSL do for `req -newkey ec`)
    instead of naming it, and mbedTLS then finds the named curve by comparing every parameter.
    Two things stopped that from working for P-256, P-384 and P-521: the generator is only read
    when it is compressed (an uncompressed one is rejected), and `a` is compared as stored, but the
    a = -3 groups keep it as zero. The patch reads both point forms and accepts `a == p - 3` for
    those groups; nothing else changes.
    """
    original = (src / 'library' / 'pkparse.c').read_text(encoding='utf-8')
    compare = '            mbedtls_mpi_cmp_mpi(&grp->A, &ref.A) == 0 &&\n'
    anchor = '/*\n * Find the group id associated with an (almost filled) group'
    point = ('        if (ret != MBEDTLS_ERR_ECP_FEATURE_UNAVAILABLE ||\n'
             '            (p[0] != 0x02 && p[0] != 0x03) ||\n'
             '            len != mbedtls_mpi_size(&grp->P) + 1 ||\n'
             '            mbedtls_mpi_read_binary(&grp->G.X, p + 1, len - 1) != 0 ||\n'
             '            mbedtls_mpi_lset(&grp->G.Y, p[0] - 2) != 0 ||\n'
             '            mbedtls_mpi_lset(&grp->G.Z, 1) != 0) {\n')
    function = 'static int pk_group_from_specified(const mbedtls_asn1_buf *params, mbedtls_ecp_group *grp)\n'
    for text in (compare, anchor, point, function):
        if original.count(text) != 1:
            raise RuntimeError('mbedtls: unrecognized pkparse.c; review the explicit-curve patch')
    helpers = (
        '/* The a = -3 groups keep A unset: an explicit `a` equal to P - 3 is that group\'s. */\n'
        'static int pk_a_matches(const mbedtls_mpi *a, const mbedtls_ecp_group *ref)\n'
        '{\n'
        '    mbedtls_mpi sum;\n'
        '    int same = mbedtls_mpi_cmp_mpi(a, &ref->A) == 0;\n'
        '\n'
        '    if (!same && mbedtls_mpi_cmp_int(&ref->A, 0) == 0) {\n'
        '        mbedtls_mpi_init(&sum);\n'
        '        same = mbedtls_mpi_add_int(&sum, a, 3) == 0 && mbedtls_mpi_cmp_mpi(&sum, &ref->P) == 0;\n'
        '        mbedtls_mpi_free(&sum);\n'
        '    }\n'
        '    return same;\n'
        '}\n\n')
    reader = (
        '/* The generator as the group comparison wants it: X and Y (or Y\'s parity when compressed). */\n'
        'static int pk_read_generator(mbedtls_ecp_group *grp, const unsigned char *p, size_t len)\n'
        '{\n'
        '    size_t size = mbedtls_mpi_size(&grp->P);\n'
        '\n'
        '    if ((p[0] == 0x02 || p[0] == 0x03) && len == size + 1) {\n'
        '        if (mbedtls_mpi_read_binary(&grp->G.X, p + 1, size) != 0 ||\n'
        '            mbedtls_mpi_lset(&grp->G.Y, p[0] - 2) != 0) {\n'
        '            return -1;\n'
        '        }\n'
        '    } else if (p[0] == 0x04 && len == 2 * size + 1) {\n'
        '        if (mbedtls_mpi_read_binary(&grp->G.X, p + 1, size) != 0 ||\n'
        '            mbedtls_mpi_read_binary(&grp->G.Y, p + 1 + size, size) != 0) {\n'
        '            return -1;\n'
        '        }\n'
        '    } else {\n'
        '        return -1;\n'
        '    }\n'
        '    return mbedtls_mpi_lset(&grp->G.Z, 1);\n'
        '}\n\n')
    patched = original.replace(function, reader + function)
    patched = patched.replace(anchor, helpers + anchor)
    patched = patched.replace(compare, '            pk_a_matches(&grp->A, &ref) &&\n')
    patched = patched.replace(point, '        if (ret != MBEDTLS_ERR_ECP_FEATURE_UNAVAILABLE ||\n'
                                     '            pk_read_generator(grp, p, len) != 0) {\n')
    out = tmp / 'mbedtls-patched'
    out.mkdir()
    (out / 'pkparse.c').write_text(patched, encoding='utf-8')
    return out / 'pkparse.c'


def prepare_rpmalloc2(src: Path, tmp: Path) -> Path:
    """Build copy of rpmalloc 2.0 with the heap and thread exit fixes in
    stdlib/internal/bindings/rpmalloc2/first-class-heaps.patch, which says what each one is for."""
    from binding_providers.prepare_rpmalloc import patch_command
    staged = tmp / 'rpmalloc2-patched'
    (staged / 'rpmalloc').mkdir(parents=True)
    for name in ('rpmalloc.c', 'rpmalloc.h', 'malloc.c'):
        shutil.copyfile(src / 'rpmalloc' / name, staged / 'rpmalloc' / name)
    patch = ROOT / 'stdlib/internal/bindings/rpmalloc2/first-class-heaps.patch'
    subprocess.run(patch_command(), input=patch.read_bytes(), cwd=staged, check=True, capture_output=True)
    return staged


def compile_units(name: str, lib: dict, src: Path, tmp: Path, plat: str) -> list[Path]:
    """Object files of one library: its one-line `code` unit, or the `units` of its source."""
    if name == 'xxhash070' and plat == 'windows-arm64':
        src = prepare_xxhash_arm64_source(src, tmp)
    if name == 'rpmalloc2':
        src = prepare_rpmalloc2(src, tmp)
    if 'code' in lib:
        unit = tmp / f'jai_{name}_unit.c'
        unit.write_text(lib['code'], encoding='utf-8')
        units = [unit]
    else:
        units = [src / rel for rel in lib.get('units', [])]
        if name == 'mbedtls':
            units = [prepare_mbedtls_pkparse(src, tmp) if u == src / 'library' / 'pkparse.c' else u for u in units]
        # Files of this repository that belong to the library (a configuration header, glue code,
        # or all of it for a `source: repo` library), plus those only one OS compiles.
        units += [ROOT / lib['local'] / rel for rel in lib.get('local_units', [])]
        units += [ROOT / lib['local'] / rel for rel in lib.get('platform_units', {}).get(plat.split('-')[0], [])]
    if plat in WASM_TARGETS:
        units += [WASM_SUPPORT / rel for rel in lib['wasm'].get('units', [])]
    if 'support' in lib:
        # Glue the library's own sources lack (see tools/bindings/sources.json), as one more unit.
        support = tmp / f'jai_{name}_support.{lib.get("support_suffix", "cpp")}'
        support.write_text(lib['support'], encoding='utf-8')
        units.append(support)
    flags = ['-O2', '-w', '-I', str(src)]
    cxx_flags = ['-std=c++14', '-fno-exceptions', '-fno-rtti', '-fno-threadsafe-statics']
    flags += [f'-I{src / d}' for d in lib.get('include', [])]
    if 'local' in lib:
        flags.append(f'-I{ROOT / lib["local"]}')
    flags += [f'-D{d}' for d in lib.get('defines', [])]
    flags += lib.get('cflags', [])
    if plat in WASM_TARGETS:
        # Freestanding: Clang's own headers (stddef.h, limits.h, stdarg.h) and WASM_SUPPORT's,
        # whose C functions jaic's wasm runtime defines (stdlib/internal/wasi-runtime).
        # A C++ library also reads the C++ and C headers of WASM_SUPPORT/cxx (its `include`).
        flags += [*WASM_CFLAGS, *(f'-I{WASM_SUPPORT / d}' for d in lib['wasm'].get('include', [])), f'-I{WASM_SUPPORT}',
                  *(f'-D{d}' for d in lib['wasm'].get('defines', []))]
        compiler = [llvm.require('clang'), f'--target={WASM_TARGETS[plat]}']
        cxx = compiler
        suffix = 'o'
    elif plat in CROSS_PREFIXES:
        # Static archives for a cross link (`-l<name>`), built by the cross toolchain; a MinGW
        # executable runs on Windows with no DLL beside it.
        windows = ['-D_CRT_SECURE_NO_WARNINGS'] if plat in MINGW_PREFIXES else ['-fPIC']
        compiler = [f'{CROSS_PREFIXES[plat]}-gcc', *windows]
        cxx = [f'{CROSS_PREFIXES[plat]}-g++', *windows]
        suffix = 'o'
    elif plat.startswith('windows'):
        # Code for the static C runtime (`/MT`: plain `fopen`, no `__imp_fopen`) that names no
        # runtime library (`/Zl`). The archives then link into executables with either runtime:
        # Clang's driver links `libcmt` when it only links, Visual Studio's link.exe gets
        # `/DEFAULTLIB:msvcrt` from jaic, and MSVC's link.exe cannot resolve the `__imp_`
        # references of `/MD` code against `libcmt`.
        compiler = ['clang', f'--target={WINDOWS_TRIPLES[plat]}', '-fms-runtime-lib=static',
                    '-fms-omit-default-lib', '-D_CRT_SECURE_NO_WARNINGS']
        cxx = compiler  # Clang's driver compiles `.cpp` as C++
        suffix = 'obj'
    else:
        compiler = ['cc', '-fPIC']
        cxx = ['c++', '-fPIC']
        suffix = 'o'
    objects = []
    for unit in units:
        obj = tmp / f'{unit.stem}.{suffix}'
        # C++ units (meshoptimizer) need no exceptions or RTTI, so no C++ runtime library links in.
        command = [*cxx, *cxx_flags] if unit.suffix in ('.cpp', '.cc') else compiler
        # Flags one unit needs on one OS: raylib's GLFW unit is Objective-C on macOS.
        unit_flags = lib.get('unit_cflags', {}).get(unit.relative_to(src).as_posix() if unit.is_relative_to(src) else '', {}).get(plat.split('-')[0], [])
        subprocess.run([*command, *flags, *unit_flags, '-c', str(unit), '-o', str(obj)], check=True)
        objects.append(obj)
    return objects


def windows_exports(objects: list[Path], tmp: Path, name: str, cxx: bool = False) -> Path:
    """A module-definition file exporting every external symbol the objects define, so the DLL
    serves `GetProcAddress` the way a shared library's symbol table does elsewhere."""
    listing = subprocess.run(['llvm-nm', '--extern-only', '--defined-only', *map(str, objects)],
                             check=True, capture_output=True, text=True, encoding='utf-8').stdout
    exports = set()
    for line in listing.splitlines():
        parts = line.split()
        # Compiler-generated names (`__real@...` constants, C++ decorations) are not API. A C++
        # library (`cxx_exports`) is: its MSVC-decorated names (`?Begin@ImGui@@YA...`, `??0...`
        # constructors) are what the bindings name, but not vtables, string constants and the like.
        if len(parts) != 3 or parts[1] not in 'TDBR':
            continue
        symbol = parts[2]
        if cxx and symbol.startswith('?'):
            keep = re.search(r'^\?\?[_$]|[$.]', symbol) is None
        else:
            keep = re.search(r'^__|[@?$.]', symbol) is None
        if keep:
            exports.add(symbol + ('' if parts[1] == 'T' else ' DATA'))
    definitions = tmp / f'{name}.def'
    definitions.write_text(f'LIBRARY {name}\nEXPORTS\n' + ''.join(f'  {e}\n' for e in sorted(exports)), encoding='utf-8')
    return definitions


def install_prebuilt(lib: dict, src: Path, out: Path, plat: str) -> None:
    """Copy the files of an official binary release into `out` (the manifest's `prebuilt` entry
    for `plat` maps files of the release to their names there)."""
    for rel, target in lib['prebuilt'][plat]['files'].items():
        shutil.copy(src / rel, out / target)


# Symbols a build for macOS or Linux must not leave undefined: the C++ runtime library is not
# linked into executables that use the archives (see "C++ libraries" in tools/native_libs/build_native_libs.py).
CXX_RUNTIME = re.compile(r'^_?(_Z(nw|na|dl|da|St|NSt|NKSt|TV|TI|TS)|__cxa_(?!atexit|finalize|thread_atexit)|__gxx_|_ZGV)')


def check_no_cxx_runtime(name: str, objects: list[Path]) -> None:
    # Undefined in one object but defined in another (meshoptimizer's `operator new` unit) is fine.
    listing = subprocess.run(['nm', *map(str, objects)], check=True, capture_output=True, text=True, encoding='utf-8').stdout
    defined, undefined = set(), set()
    for line in listing.splitlines():
        parts = line.split()
        if len(parts) == 2 and parts[0] == 'U':
            undefined.add(parts[1])
        elif len(parts) == 3 and parts[1] not in 'uUwv':
            defined.add(parts[2])
    needed = sorted(n for n in undefined - defined if CXX_RUNTIME.match(n))
    if needed:
        sys.exit(f'{name}: needs the C++ runtime library ({", ".join(needed[:8])}); '
                 'compile without exceptions, RTTI and thread-safe statics, or supply the symbols')


def rpmalloc_libraries() -> list[str]:
    """The allocator profile libraries the stdlib's `rpmalloc` binds (one SDK and one callbacks
    library per profile in tools/binding_providers/ci-rpmalloc-profiles.json)."""
    from binding_providers.rpmalloc_profiles import PROFILES
    return [profile[kind] for profile in PROFILES for kind in ('sdk', 'callbacks')]


def build_rpmalloc(src: Path, out: Path, plat: str) -> None:
    """Build every profile of the patched rpmalloc SDK and its callback adapters, and copy the
    static and shared libraries (not the build's intermediate files) into `out`."""
    from binding_providers.build_rpmalloc import build as build_profiles
    from binding_providers.prepare_rpmalloc import prepare
    suffix = 'dylib' if sys.platform == 'darwin' else 'so'
    with tempfile.TemporaryDirectory() as tmp_name:
        tmp = Path(tmp_name)
        build_profiles(tmp / 'build', source=prepare(src, tmp / 'source'), target=WINDOWS_TRIPLES.get(plat))
        if plat in WINDOWS_TRIPLES:
            (out / 'dynamic-imports').mkdir(exist_ok=True)
            for name in rpmalloc_libraries():
                for file in (f'{name}.lib', f'{name}.dll', f'dynamic-imports/{name}.lib'):
                    shutil.copy2(tmp / 'build' / file, out / file)
            return
        for name in rpmalloc_libraries():
            for ext in ('a', suffix):
                shutil.copy2(tmp / 'build' / f'lib{name}.{ext}', out / f'lib{name}.{ext}')
        if suffix == 'dylib':
            # The callback adapters find their SDK beside themselves; Homebrew rewrites install names.
            for name in rpmalloc_libraries():
                subprocess.run(['install_name_tool', '-id', f'@rpath/lib{name}.dylib', str(out / f'lib{name}.dylib')], check=True)


def build(name: str, lib: dict, src: Path, out: Path, plat: str) -> None:
    if 'prebuilt' in lib:
        install_prebuilt(lib, src, out, plat)
        return
    if lib.get('builder') == 'rpmalloc':
        build_rpmalloc(src, out, plat)
        return
    if lib.get('builder') == 'sdl3':
        from bindings import sdl3_native
        sdl3_native.build(out, plat)
        return
    with tempfile.TemporaryDirectory() as tmp_name:
        tmp = Path(tmp_name)
        objects = compile_units(name, lib, src, tmp, plat)
        static = out / static_name(name, plat)
        static.unlink(missing_ok=True)
        if plat in WASM_TARGETS:
            subprocess.run([llvm.require('llvm-ar'), 'rcs', str(static), *map(str, objects)], check=True)
            return
        if plat in CROSS_PREFIXES:
            subprocess.run([f'{CROSS_PREFIXES[plat]}-ar', 'rcs', str(static), *map(str, objects)], check=True)
            return
        if plat.startswith('windows'):
            subprocess.run(['llvm-lib', '/nologo', f'/out:{static}', *map(str, objects)], check=True)
            definitions = windows_exports(objects, tmp, name, lib.get('cxx_exports', False))
            # Retain the real matching import archive separately from the static
            # archive. The interpreter requires DLL provider metadata, not .obj bodies.
            imports = out / 'dynamic-imports'
            imports.mkdir(parents=True, exist_ok=True)
            import_library = imports / f'{name}.lib'
            import_library.unlink(missing_ok=True)
            # The DLL carries its own copy of the static runtime (what `jaic -interp` loads).
            subprocess.run(['clang', f'--target={WINDOWS_TRIPLES[plat]}', '-fms-runtime-lib=static', '-shared',
                            '-o', str(out / f'{name}.dll'), *map(str, objects), f'-Wl,/DEF:{definitions}',
                            '-Wl,/DEFAULTLIB:libcmt', f'-Wl,/IMPLIB:{import_library}',
                            *lib.get('link', {}).get('windows', [])], check=True)
            return
        check_no_cxx_runtime(name, objects)
        subprocess.run(['ar', 'rcs', str(static), *map(str, objects)], check=True)
        shared_ext = 'dylib' if plat.startswith('macos') else 'so'
        shared = out / f'lib{name}.{shared_ext}'
        args = ['cc', '-shared', '-o', str(shared), *map(str, objects), '-lm',
                *lib.get('link', {}).get(plat.split('-')[0], [])]
        if shared_ext == 'dylib':
            # Executables find it through their rpath, not the working directory. The header
            # padding lets Homebrew rewrite the install name when it installs a release archive.
            args += [f'-Wl,-install_name,@rpath/lib{name}.dylib', '-Wl,-headerpad_max_install_names']
        subprocess.run(args, check=True)


def shipped_files(manifest: dict, plat: str) -> list[str]:
    """Every file a complete build for `plat` leaves in its output directory: for each library its
    static archive and (outside MinGW, whose archives are all there is) its shared library, or the
    files of its official binaries, and the licence files of each source."""
    files, sources = [], set()
    for name, lib in sorted(manifest['libraries'].items()):
        if not wanted(lib, plat):
            continue
        if 'prebuilt' in lib:
            files += lib['prebuilt'][plat]['files'].values()
            sources.add(lib['prebuilt'][plat]['source'])
            continue
        if lib.get('builder') == 'rpmalloc':
            ext = 'dylib' if plat.startswith('macos') else 'so'
            for profile in rpmalloc_libraries():
                files += ([f'{profile}.lib', f'{profile}.dll', f'dynamic-imports/{profile}.lib']
                          if plat.startswith('windows') and plat not in MINGW_PREFIXES
                          else [f'lib{profile}.a', f'lib{profile}.{ext}'])
            sources.add(lib['source'])
            continue
        files.append(static_name(name, plat))
        if plat.startswith('windows') and plat not in MINGW_PREFIXES:
            files.append(f'{name}.dll')
            if lib.get('builder') != 'sdl3':
                files.append(f'dynamic-imports/{name}.lib')
        elif not is_cross_platform(plat):
            files.append(f'lib{name}.{"dylib" if plat.startswith("macos") else "so"}')
        if lib.get('builder') == 'sdl3':
            files += ['sdl3/build.json', 'sdl3/static-link-libraries.txt', 'sdl3/SDL_build_config.h', 'sdl3/installed-headers.json', 'sdl3/sdk/include/SDL3/SDL.h', 'licenses/sdl3/THIRD-PARTY-NOTICES.txt']
            if plat.startswith('windows'):
                files.append('SDL3-import.lib')
        if lib['source'] != 'repo':
            sources.add(lib['source'])
    for source in sorted(sources):
        for entry in manifest['sources'][source].get('license', []):
            named = entry if isinstance(entry, str) else entry.get('as') or entry['file']
            files.append(f'licenses/{source}/{named.split("/")[-1]}')
    return files


def source_dir(name: str) -> Path:
    """The fetched copy of a pinned source that only tests use (`meow_hash`), for an
    include path. Stops with the fetch command when it is absent or does not match its hashes;
    nothing else stands in for it."""
    spec = load_manifest()['sources'][name]
    base = sources_dir() / name / spec['revision']
    if not all((base / rel).is_file() and sha256_file(base / rel) == digest
               for rel, digest in spec['files'].items()):
        sys.exit(f'{name} is not fetched: run python3 tools/native_libs/build_native_libs.py '
                 f'--fetch {name}')
    return base


def copy_licenses(name: str, source: dict, src: Path, out: Path) -> None:
    """Put the licence files of a source (`license` in the manifest) into `<out>/licenses/<name>/`,
    so a package that ships the libraries ships their licences. An entry is a path inside the
    source, or `{"file": path, "head": N, "as": name}` for a licence that is only a file's first N
    lines (saved under `name`)."""
    target = out / 'licenses' / name
    target.mkdir(parents=True, exist_ok=True)
    for entry in source.get('license', []):
        rel, head, as_name = (entry, None, None) if isinstance(entry, str) else (
            entry['file'], entry.get('head'), entry.get('as'))
        text = (src / rel).read_bytes()
        if head:
            text = b''.join(text.splitlines(keepends=True)[:head])
        (target / (as_name or Path(rel).name)).write_bytes(text)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('names', nargs='*', help='libraries to build (default: all for the platform)')
    parser.add_argument('--platform', default=None,
                        help='output directory name, e.g. windows-arm64 (default: the host\'s)')
    parser.add_argument('--out', type=Path, default=None,
                        help='directory to write the libraries to (default: the main checkout\'s '
                             'target/native-libs/<platform>); release.yml builds into the package')
    parser.add_argument('--fetch', action='store_true',
                        help='only download and verify the named sources (not libraries), e.g. the '
                             'meow_hash headers the native test checks include')
    parser.add_argument('--print-out-dir', action='store_true',
                        help='print this checkout\'s output directory for the platform (what `jaic` links from), and stop')
    parser.add_argument('--missing', action='store_true',
                        help='build only the libraries missing from the default output directory '
                             '(CI restores it from a cache keyed on this manifest)')
    args = parser.parse_args()
    plat = args.platform or host_platform()
    if args.print_out_dir:
        print(output_dir(plat))
        return
    if not is_cross_platform(plat) and plat.split('-')[0] != host_platform().split('-')[0]:
        sys.exit(f'{plat}: libraries are built on the platform they are for '
                 f'(or cross-built for {", ".join([*CROSS_PREFIXES, *WASM_TARGETS])})')
    if plat.startswith('windows') and plat not in WINDOWS_TRIPLES and plat not in MINGW_PREFIXES:
        sys.exit(f'{plat}: not one of {", ".join([*WINDOWS_TRIPLES, *MINGW_PREFIXES])}')
    manifest = load_manifest()
    if args.fetch:
        for name in args.names:
            if name not in manifest['sources']:
                sys.exit(f'unknown source {name!r}')
            print(f'fetched {name} -> {fetch(manifest["sources"][name], sources_dir() / name)}')
        return
    names = args.names or sorted(n for n, lib in manifest['libraries'].items() if wanted(lib, plat))
    if args.missing:
        if args.out:
            sys.exit('--missing looks in the default output directory; it cannot be used with --out')
        names = [name for name in names if name in missing(plat)]
    # Downloaded libraries are completed with the built ones in the checkout's folder; a package (`--out`) gets
    # them from their recipe (tools/native_libs/provided_libs.py).
    fetched = [] if args.out else (fetched_libraries(plat) if not args.names else
                                   [n for n in args.names if n in fetched_libraries(plat)])
    names = [n for n in names if n not in fetched]
    if args.missing:
        fetched = [n for n in fetched if n in missing_fetched(plat)]
    sdl3_only = args.names == ['SDL3']  # SDL3's clean-room cache stays in this checkout
    out = (args.out or output_dir(plat)).resolve()
    out.mkdir(parents=True, exist_ok=True)
    # Downloaded sources stay in the shared cache, never in --out (which may be a package).
    cache = repo_output_dir('sdl3') if sdl3_only else sources_dir()
    # Only this checkout's own folder takes builds from the store and keeps keys, which `missing()` reads;
    # a package (`--out`) is built directly and ships none.
    shared = out == output_dir(plat).resolve()

    def build_into(name: str, lib: dict, target: Path, licensed: set) -> None:
        if lib.get('builder') == 'sdl3':
            build(name, lib, ROOT, target, plat)
            return
        # A library with official binaries (`prebuilt`) names its source per platform.
        source_name = lib['prebuilt'][plat]['source'] if 'prebuilt' in lib else lib['source']
        if source_name == 'repo':
            # Written in this repository (the audio output, the callback context): no download.
            build(name, lib, ROOT, target, plat)
            return
        src = fetch(manifest['sources'][source_name], cache / source_name)
        build(name, lib, src, target, plat)
        if source_name not in licensed:
            licensed.add(source_name)
            copy_licenses(source_name, manifest['sources'][source_name], src, target)

    licensed = set()
    for name in names:
        lib = manifest['libraries'].get(name)
        if lib is None:
            sys.exit(f'unknown library {name!r}')
        if not shared:
            build_into(name, lib, out, licensed)
            print(f'built {name} -> {out}')
            continue
        store = store_dir(plat, name, library_key(name, manifest))
        if (store / COMPLETE).is_file():
            print(f'reused {name} from {store}')
        else:
            shutil.rmtree(store, ignore_errors=True)
            store.mkdir(parents=True)
            build_into(name, lib, store, set())
            (store / COMPLETE).write_text('', encoding='utf-8')
            print(f'built {name} -> {store}')
        link_store(store, out)
        record_key(name, out)
    for name in fetched:
        complete_fetched(name, plat)
    if not args.names:
        expected = [*shipped_files(manifest, plat),
                    *(f for n in (fetched_libraries(plat) if shared else []) for f in fetched_files(n, plat))]
        absent = [f for f in expected if not (out / f).exists()]
        if absent:
            sys.exit(f'{out}: missing after the build: {", ".join(absent)}')
        print(f'checked: all {len(expected)} files of {plat} are in {out}')


if __name__ == '__main__':
    main()
