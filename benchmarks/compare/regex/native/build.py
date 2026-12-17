"""Builds the C-ABI regex shims that benches/native-<library>.jai bind: `libregexshim_<engine>.{so,dylib}`.

    python3 benchmarks/compare/regex/native/build.py --out DIR [--engines rust,re2,pcre2,ctre,hyperscan]

Rust regex and regex-automata come from `rust/Cargo.lock` (`cargo build --release --locked`); CTRE is fetched by git
at the pinned commit below; RE2, PCRE2 and Hyperscan are the installed libraries, found with pkg-config, and their
versions are printed. A missing toolchain or library stops the build with the command that installs it.
The shims are not sandboxed: they are our code, built from our sources and the pinned ones.
"""
from __future__ import annotations

import argparse
import platform
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent

# CTRE's tag and commit are pinned in tools/test-data.toml.
_CTRE = tomllib.loads((HERE.parents[3] / 'tools' / 'test-data.toml').read_text(encoding='utf-8'))['ctre']
CTRE_URL = f"https://github.com/{_CTRE['repo']}"
CTRE_TAG = _CTRE['tag']
CTRE_COMMIT = _CTRE['commit']

SUFFIX = '.dylib' if platform.system() == 'Darwin' else '.so'

# engine -> (pkg-config module, install hint)
SYSTEM = {
    're2': ('re2', 'apt install libre2-dev | brew install re2'),
    'pcre2': ('libpcre2-8', 'apt install libpcre2-dev | brew install pcre2'),
    'hyperscan': ('libhs', 'apt install libhyperscan-dev | brew install vectorscan (hyperscan on x86)'),
}
ENGINES = ['rust', 're2', 'pcre2', 'ctre', 'hyperscan']


class BuildError(Exception):
    """A tool or library is missing, or a build failed; the message says what to install or what failed."""


def run(command: list, **options) -> subprocess.CompletedProcess:
    result = subprocess.run([str(part) for part in command], text=True, capture_output=True, check=False, **options)
    if result.returncode != 0:
        raise BuildError(f'{" ".join(str(part) for part in command)} failed:\n{(result.stdout + result.stderr)[-2000:]}')
    return result


def compiler() -> str:
    for name in ('c++', 'g++', 'clang++'):
        if shutil.which(name):
            return name
    raise BuildError('no C++ compiler found: apt install g++ | xcode-select --install')


def library(path: Path) -> Path:
    return path.parent / f'{path.stem}{SUFFIX}'


def pkg_config(module: str, hint: str) -> tuple[list[str], list[str], str]:
    if not shutil.which('pkg-config'):
        raise BuildError('pkg-config not found: apt install pkg-config | brew install pkg-config')
    found = subprocess.run(['pkg-config', '--exists', module], check=False)
    if found.returncode != 0:
        raise BuildError(f'{module} not found by pkg-config: {hint}')
    cflags = run(['pkg-config', '--cflags', module]).stdout.split()
    libs = run(['pkg-config', '--libs', module]).stdout.split()
    return cflags, libs, run(['pkg-config', '--modversion', module]).stdout.strip()


def shared_flags() -> list[str]:
    return ['-std=c++20', '-O2', '-fPIC', '-shared', '-fvisibility=hidden', '-w',
            *(['-undefined', 'error'] if platform.system() == 'Darwin' else [])]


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


def build_system(engine: str, out: Path) -> str:
    module, hint = SYSTEM[engine]
    cflags, libs, version = pkg_config(module, hint)
    target = out / f'libregexshim_{engine}{SUFFIX}'
    run([compiler(), *shared_flags(), *cflags, HERE / 'cpp' / f'{engine}.cpp', '-o', target, *libs,
         *install_name(out, target.name)])
    return f'{module} {version}'


def fetch_ctre(work: Path) -> Path:
    if not shutil.which('git'):
        raise BuildError('git not found: apt install git | xcode-select --install')
    checkout = work / 'ctre'
    if not (checkout / '.git').exists():
        checkout.mkdir(parents=True)
        run(['git', 'init', '-q', checkout])
    head = subprocess.run(['git', '-C', checkout, 'rev-parse', 'HEAD'], text=True, capture_output=True, check=False).stdout.strip()
    if head != CTRE_COMMIT:
        try:
            run(['git', '-C', checkout, 'fetch', '-q', '--depth', '1', CTRE_URL, CTRE_COMMIT])
        except BuildError as error:
            raise BuildError(f'could not fetch CTRE {CTRE_TAG} from {CTRE_URL} (needs network access to github.com): {error}')
        run(['git', '-C', checkout, 'checkout', '-q', 'FETCH_HEAD'])
    return checkout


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
            versions[engine] = build_system(engine, out)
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
