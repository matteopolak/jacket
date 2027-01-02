"""Builds the C-ABI regex shims that benches/native-<library>.jai bind: `libregexshim_<engine>.{so,dylib}`.

    python3 benchmarks/compare/regex/native/build.py --out DIR [--engines rust,re2,pcre2,ctre,hyperscan]

Rust regex and regex-automata come from `rust/Cargo.lock` (`cargo build --release --locked`). CTRE, RE2 (with
Abseil), PCRE2 and Hyperscan are fetched by git at the commits pinned in tools/test-data.toml, built with cmake into a
private prefix under `--out`, and linked statically into the shim; a library installed on the machine is never used.
The versions are printed. A missing tool stops the build with the command that installs it.
The shims are not sandboxed: they are our code, built from our sources and the pinned ones.

Each engine finds the same counts as Jacket or the run stops, though they match differently: `\\w` and `\\b` of RE2, CTRE
and Hyperscan are ASCII, the Rust DFA has no captures or Unicode `\\b`, and Hyperscan has no captures, so its
`log_parse` is a match test. CTRE compiles its patterns with the C++ build, so it has no `compile_email`.
"""
from __future__ import annotations

import argparse
import os
import platform
import shutil
import subprocess
import sys
import tarfile
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.test_data import archive, source  # noqa: E402  (the pinned archives, SHA-256 checked)

# The sources' tags and commits are pinned in tools/test-data.toml.
_PINNED = tomllib.loads((HERE.parents[3] / 'tools' / 'test-data.toml').read_text(encoding='utf-8'))
_CTRE = _PINNED['ctre']
CTRE_URL = f"https://github.com/{_CTRE['repo']}"
CTRE_TAG = _CTRE['tag']
CTRE_COMMIT = _CTRE['commit']
# engine -> pinned source name -> its entry
PINS = {
    're2': {'re2': _PINNED['re2']},
    'pcre2': {'pcre2': _PINNED['pcre2']},
    'hyperscan': {'hyperscan': _PINNED['hyperscan']},
}

SUFFIX = '.dylib' if platform.system() == 'Darwin' else '.so'

# engine -> the pkg-config module its build installs
MODULES = {'re2': 're2', 'pcre2': 'libpcre2-8', 'hyperscan': 'libhs'}
ENGINES = ['rust', 're2', 'pcre2', 'ctre', 'hyperscan']


class BuildError(Exception):
    """A tool or library is missing, or a build failed; the message says what to install or what failed."""


def run(command: list, **options) -> subprocess.CompletedProcess:
    result = subprocess.run([str(part) for part in command], text=True, capture_output=True, check=False, **options)
    if result.returncode != 0:
        output = result.stdout + result.stderr
        hint = '\nHyperscan needs Boost headers: apt install libboost-dev | brew install boost' if 'Boost' in output else ''
        raise BuildError(f'{" ".join(str(part) for part in command)} failed:\n{output[-2000:]}{hint}')
    return result


def compiler() -> str:
    for name in ('c++', 'g++', 'clang++'):
        if shutil.which(name):
            return name
    raise BuildError('no C++ compiler found: apt install g++ | xcode-select --install')


def library(path: Path) -> Path:
    return path.parent / f'{path.stem}{SUFFIX}'


def need(tool: str, hint: str) -> None:
    if not shutil.which(tool):
        raise BuildError(f'{tool} not found: {hint}')


def fetch(engine: str, name: str, work: Path) -> Path:
    """Checks out the pinned commit of the source `name` of `engine` under `work`, fetching it by hash."""
    need('git', 'apt install git | xcode-select --install')
    pin = PINS[engine][name]
    url = f"https://github.com/{pin['repo']}"
    checkout = work / 'src' / name
    if not (checkout / '.git').exists():
        checkout.mkdir(parents=True)
        run(['git', 'init', '-q', checkout])
    head = subprocess.run(['git', '-C', checkout, 'rev-parse', 'HEAD'], text=True, capture_output=True, check=False).stdout.strip()
    if head != pin['commit']:
        try:
            run(['git', '-C', checkout, 'fetch', '-q', '--depth', '1', url, pin['commit']])
        except BuildError as error:
            raise BuildError(f"could not fetch {name} {pin['tag']} from {url} (needs network access to github.com): {error}")
        run(['git', '-C', checkout, 'checkout', '-q', 'FETCH_HEAD'])
        # Sources that vendor another project (PCRE2's sljit) name it as a submodule at an exact commit.
        if (checkout / '.gitmodules').is_file():
            run(['git', '-C', checkout, 'submodule', 'update', '--init', '--depth', '1'])
    return checkout


def unpack_abseil(work: Path) -> Path:
    """RE2's Abseil: the release pinned for the protobuf conformance runner too (tools/test-data.toml), downloaded
    and checked against its SHA-256, then unpacked under `work`."""
    root = source('abseil-cpp').get('root')
    destination = work / 'src'
    if not (destination / root / 'CMakeLists.txt').is_file():
        destination.mkdir(parents=True, exist_ok=True)
        with tarfile.open(archive('abseil-cpp')) as bundle:
            bundle.extractall(destination, filter='data')
    return destination / root


def cmake_install(source: Path, work: Path, prefix: Path, options: list[str]) -> None:
    """Builds `source` as position-independent static libraries and installs them into `prefix`."""
    build = work / 'build' / source.name
    work.mkdir(parents=True, exist_ok=True)
    # Hyperscan's configure step writes an object file into the current folder.
    run(['cmake', '-S', source, '-B', build, '-DCMAKE_BUILD_TYPE=Release', f'-DCMAKE_INSTALL_PREFIX={prefix}',
         '-DCMAKE_INSTALL_LIBDIR=lib', '-DCMAKE_POSITION_INDEPENDENT_CODE=ON', '-DBUILD_SHARED_LIBS=OFF', *options], cwd=work)
    run(['cmake', '--build', build, '--parallel', str(min(4, os.cpu_count() or 1))], cwd=work)
    run(['cmake', '--install', build], cwd=work)


def build_pinned(engine: str, work: Path) -> Path:
    """Builds the sources of `engine` into a private prefix and returns it."""
    need('cmake', 'apt install cmake | brew install cmake')
    prefix = work / 'prefix' / engine
    if engine == 're2':
        cmake_install(unpack_abseil(work), work, prefix,
                      ['-DABSL_PROPAGATE_CXX_STD=ON', '-DABSL_BUILD_TESTING=OFF', '-DCMAKE_CXX_STANDARD=17'])
        cmake_install(fetch(engine, 're2', work), work, prefix,
                      ['-DRE2_BUILD_TESTING=OFF', f'-DCMAKE_PREFIX_PATH={prefix}', '-DCMAKE_CXX_STANDARD=17'])
    elif engine == 'pcre2':
        cmake_install(fetch(engine, 'pcre2', work), work, prefix,
                      ['-DPCRE2_SUPPORT_JIT=ON', '-DPCRE2_BUILD_PCRE2GREP=OFF', '-DPCRE2_BUILD_TESTS=OFF'])
    else:
        if platform.machine().lower() not in ('x86_64', 'amd64'):
            raise BuildError(f'Hyperscan builds only for x86_64, and this machine is {platform.machine()}')
        need('ragel', 'apt install ragel | brew install ragel')
        cmake_install(fetch(engine, 'hyperscan', work), work, prefix,
                      ['-DBUILD_STATIC_LIBS=ON', '-DFAT_RUNTIME=OFF', '-DBUILD_EXAMPLES=OFF', '-DCMAKE_CXX_FLAGS=-Wno-error'])
    return prefix


def pkg_config(module: str, prefix: Path) -> tuple[list[str], list[str], str]:
    """The flags and version of `module` as the build in `prefix` installed it. Only that prefix is searched."""
    need('pkg-config', 'apt install pkg-config | brew install pkg-config')
    env = {**os.environ, 'PKG_CONFIG_LIBDIR': str(prefix / 'lib' / 'pkgconfig')}
    found = subprocess.run(['pkg-config', '--exists', module], env=env, check=False)
    if found.returncode != 0:
        raise BuildError(f'{module} was not installed into {prefix}')

    def ask(*flags: str) -> str:
        return run(['pkg-config', *flags, module], env=env).stdout

    return ask('--cflags').split(), ask('--static', '--libs').split(), ask('--modversion').strip()


def shared_flags() -> list[str]:
    return ['-std=c++20', '-O2', '-fPIC', '-shared', '-fvisibility=hidden', '-w',
            *(['-undefined', 'error'] if platform.system() == 'Darwin' else ['-Wl,--exclude-libs,ALL'])]


def install_name(out: Path, name: str) -> list[str]:
    return ['-Wl,-install_name,@rpath/' + name] if platform.system() == 'Darwin' else []


def build_rust(out: Path, work: Path) -> str:
    if not shutil.which('cargo'):
        raise BuildError('cargo not found: install Rust with https://rustup.rs')
    run(['cargo', 'build', '--release', '--locked', '--manifest-path', HERE / 'rust' / 'Cargo.toml',
         '--target-dir', work / 'rust'])
    built = library(work / 'rust' / 'release' / 'libregexshim_rust')
    shutil.copy2(built, out / built.name)
    lock = (HERE / 'rust' / 'Cargo.lock').read_text(encoding='utf-8')
    versions = []
    for crate in ('regex', 'regex-automata'):
        marker = f'name = "{crate}"\nversion = "'
        if marker in lock:
            versions.append(f'{crate} {lock.split(marker)[1].split(chr(34))[0]}')
    return ', '.join(versions)


def build_system(engine: str, out: Path, work: Path) -> str:
    prefix = build_pinned(engine, work)
    cflags, libs, version = pkg_config(MODULES[engine], prefix)
    target = out / f'libregexshim_{engine}{SUFFIX}'
    # The shims include <hs/hs.h> and <re2/re2.h>: the prefix itself is an include folder.
    run([compiler(), *shared_flags(), f'-I{prefix / "include"}', *cflags, HERE / 'cpp' / f'{engine}.cpp', '-o', target, *libs,
         *install_name(out, target.name)])
    tag = PINS[engine][engine]['tag']
    return f'{engine} {tag} ({MODULES[engine]} {version})'


def fetch_ctre(work: Path) -> Path:
    PINS.setdefault('ctre', {'ctre': _CTRE})
    return fetch('ctre', 'ctre', work)


def build_ctre(out: Path, work: Path) -> str:
    include = fetch_ctre(work) / 'include'
    target = out / f'libregexshim_ctre{SUFFIX}'
    run([compiler(), *shared_flags(), f'-I{include}', HERE / 'cpp' / 'ctre.cpp', '-o', target,
         *install_name(out, target.name)])
    return f'ctre {CTRE_TAG}'


def build(out: Path, engines: list[str]) -> dict[str, str]:
    """Builds `engines` into `out`; returns what was used, by engine (`rust` covers `rust_dfa`)."""
    unknown = [name for name in engines if name not in ENGINES]
    if unknown:
        raise BuildError(f'unknown engines {unknown}; known: {ENGINES}')
    out.mkdir(parents=True, exist_ok=True)
    work = out / 'work'
    versions = {}
    for engine in engines:
        print(f'regex shims: building {engine}', file=sys.stderr)
        if engine == 'rust':
            versions[engine] = build_rust(out, work)
        elif engine == 'ctre':
            versions[engine] = build_ctre(out, work)
        else:
            versions[engine] = build_system(engine, out, work)
    return versions


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    parser.add_argument('--out', type=Path, required=True, help='folder that receives libregexshim_<engine>')
    parser.add_argument('--engines', default=','.join(ENGINES))
    args = parser.parse_args()
    try:
        versions = build(args.out.resolve(), [name for name in args.engines.split(',') if name])
    except BuildError as error:
        print(f'regex shims: {error}', file=sys.stderr)
        return 1
    for engine, version in versions.items():
        print(f'{engine}: {version}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
