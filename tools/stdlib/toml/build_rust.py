"""Build the independent release Rust TOML parser with a checked source/binary receipt.

    python3 build_rust.py --target-dir /tmp/toml-target --receipt /tmp/rust-build.json

Invoke through the shared heavy gate locally. This builds only an example; production Rust
configuration parsing and dependencies are unchanged.
"""
from __future__ import annotations
import argparse
import json
import os
from pathlib import Path
import subprocess

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.hashing import sha256_file
from toolkit.repo import ROOT


def snapshot():
    files = [ROOT / 'Cargo.toml', ROOT / 'Cargo.lock', ROOT / 'rust-toolchain.toml', ROOT / 'crates/jacket-config/Cargo.toml', *sorted((ROOT / 'crates/jacket-config').rglob('*.rs'))]
    if (ROOT / '.cargo/config.toml').is_file():
        files.append(ROOT / '.cargo/config.toml')
    return {str(path.relative_to(ROOT)): sha256_file(path) for path in files}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--target-dir', type=Path, required=True)
    parser.add_argument('--receipt', type=Path, required=True)
    args = parser.parse_args()
    sources = snapshot()
    target = args.target_dir.resolve()
    command = ['cargo', 'build', '--locked', '--release', '-p', 'jacket-config', '--example', 'toml-rust', '--target-dir', str(target), '-j', '2']
    subprocess.run(command, cwd=ROOT, env=dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_BUILD_JOBS='2'), check=True)
    if snapshot() != sources:
        raise RuntimeError('Rust parser sources changed during compilation')
    binary = target / 'release/examples' / ('toml-rust.exe' if os.name == 'nt' else 'toml-rust')
    report = dict(command=command, source_sha256=sources, binary_sha256=sha256_file(binary), rustc=subprocess.check_output(['rustc', '--version'], cwd=ROOT, text=True, encoding='utf-8').strip(), rustflags=os.environ.get('RUSTFLAGS', ''))
    args.receipt.parent.mkdir(parents=True, exist_ok=True)
    args.receipt.write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')


if __name__ == '__main__':
    main()
