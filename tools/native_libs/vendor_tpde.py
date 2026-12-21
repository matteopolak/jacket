"""Copy the pinned TPDE sources into `crates/tpde-sys/vendor/` (docs/maintainers/native/tpde-backend.md).

    python3 tools/native_libs/vendor_tpde.py [--commit HASH]

Clones TPDE and the submodules its library needs (fadec, disarm, spdlog) at the commits in
`crates/tpde-sys/vendor/SOURCE.txt`, or at `--commit`, and copies only what `crates/tpde-sys/CMakeLists.txt`
reads: no tests, tools, documentation or upstream build files, and of `tpde-llvm` only the C
template the instruction encoders are derived from. The patches in `crates/tpde-sys/patches/` are
applied afterwards.
"""
from __future__ import annotations

import argparse
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

CRATE = ROOT / 'crates' / 'tpde-sys'
VENDOR = CRATE / 'vendor'
PATCHES = CRATE / 'patches'
SOURCE = VENDOR / 'SOURCE.txt'
REPOSITORY = 'https://github.com/tpde2/tpde.git'

# What the library build reads, relative to the TPDE checkout.
KEEP = [
    'LICENSES',
    'tpde/include',
    'tpde/src/Assembler.cpp',
    'tpde/src/AssemblerElf.cpp',
    'tpde/src/ElfMapper.cpp',
    'tpde/src/FunctionWriter.cpp',
    'tpde/src/StringTable.cpp',
    'tpde/src/ValueAssignment.cpp',
    'tpde/src/base.cpp',
    'tpde/src/util',
    'tpde/src/x64',
    'tpde/src/arm64',
    'tpde-encodegen/src',
    'tpde-llvm/src/encode_template.c',
    'tpde-llvm/src/encode_template.ll',
]
# Per submodule, what its build reads.
SUBMODULES = {
    'deps/fadec': ['LICENSE', 'encode2.c', 'fadec-enc2.h', 'instrs.txt', 'parseinstrs.py'],
    'deps/disarm': ['LICENSE', 'classify.c', 'decode.c', 'desc.txt', 'disarm64.h', 'encode.c', 'feat.txt',
                    'format.c', 'parse.py'],
    'deps/spdlog': ['LICENSE', 'include'],
}


def git(*args: str, cwd: Path) -> str:
    return subprocess.run(['git', *args], cwd=cwd, check=True, capture_output=True, text=True, encoding='utf-8').stdout.strip()


def pinned_commit() -> str:
    match = re.search(r'^commit (\w+)$', SOURCE.read_text(encoding="utf-8"), re.MULTILINE)
    if not match:
        sys.exit(f'{SOURCE} names no commit; pass --commit')
    return match[1]


def copy(source: Path, target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    if source.is_dir():
        shutil.copytree(source, target)
    else:
        shutil.copy2(source, target)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--commit', help='the TPDE commit to vendor (default: the one in SOURCE.txt)')
    args = parser.parse_args()
    commit = args.commit or pinned_commit()
    with tempfile.TemporaryDirectory() as scratch:
        checkout = Path(scratch) / 'tpde'
        subprocess.run(['git', 'clone', '--quiet', REPOSITORY, str(checkout)], check=True)
        git('checkout', '--quiet', commit, cwd=checkout)
        git('submodule', 'update', '--init', '--quiet', *SUBMODULES, cwd=checkout)
        lines = [f'repository {REPOSITORY}', f'commit {git("rev-parse", "HEAD", cwd=checkout)}']
        for module in SUBMODULES:
            lines.append(f'{module} {git("rev-parse", "HEAD", cwd=checkout / module)}')
        shutil.rmtree(VENDOR, ignore_errors=True)
        for item in KEEP:
            copy(checkout / item, VENDOR / item)
        for module, items in SUBMODULES.items():
            for item in items:
                copy(checkout / module / item, VENDOR / module / item)
    SOURCE.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    for patch in sorted(PATCHES.glob('*.patch')):
        subprocess.run(['git', 'apply', '--directory', str(VENDOR.relative_to(ROOT)), str(patch)], cwd=ROOT,
                       check=True)
    print(f'vendored TPDE {lines[1].split()[1]} into {VENDOR.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
