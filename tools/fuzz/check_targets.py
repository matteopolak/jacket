#!/usr/bin/env python3
"""Checks the fuzz manifests: fuzz/stdlib/targets.json (every skip and deny has a reason and names
something that exists) and fuzz/coverage.json (every crate is fuzzed or exempt with a reason, every
target belongs to an area).

    python3 tools/fuzz/check_targets.py

This script checks the manifests of the type-driven stdlib fuzzer, `tools/fuzz/stdlib_fuzz.py`, described here. Every module under `stdlib/` is fuzzed unless `fuzz/stdlib/targets.json` skips it, and every exported procedure of a fuzzed module unless the entry denies it. It reads a module's exported procedure signatures, generates arguments from the parameter types, calls each procedure many times with edge-biased values, and reports crashes, failed asserts, check failures, hangs and violated properties. It finds bugs in Jai code, not in `jaic` (the compiler is fuzzed by the cargo-fuzz targets of `fuzz/`, run with `tools/fuzz/fuzz.py`).

`python3 tools/fuzz/fuzz.py run <Module>` runs one module in engine mode; `stdlib_fuzz.py --help` has the full options.

Two modes share the generators: a seeded mode under `jaic -interp` (deterministic, no native toolchain) and a coverage-guided mode (`--engine`) that builds the harness natively with `-sanitize address,fuzzer`.

```sh
python3 tools/fuzz/stdlib_fuzz.py String Unicode Base64 --jaic target/release/jaic --count 2000
python3 tools/fuzz/stdlib_fuzz.py String --engine --time 300
python3 tools/fuzz/stdlib_fuzz.py String --only slice --seed 2 --count 1 --max-len 0   # reproduce
python3 tools/fuzz/stdlib_fuzz.py --replay                                              # stored cases
python3 tools/fuzz/stdlib_fuzz.py --list                                                # the fuzzed modules
```
With no module names the driver fuzzes every module it finds. The procedures it cannot generate arguments for (polymorphic, `Any`, `Type`, `Code`, resizable arrays, procedure values, foreign, `#compiler` and `#compile_time`) are listed in each run as `not fuzzable: <reason>`, so the gaps stay visible.

Exit status is 1 when a finding is not listed as `known` for its module.

## How a fuzz run works

- **Discovery.** `fuzz/stdlib/discover.jai` is a metaprogram that imports the module in a child workspace and reads the type of each declaration in its `module.jai`. Every constant of procedure type is a target. Polymorphic, foreign and compile-time-only procedures and overload sets are skipped.
- **Generation.** `stdlib/Extensions/Fuzz/values.jai` fills each argument from its `Type_Info`: integers and floats at their edges, strings (empty, ASCII, valid and malformed UTF-8, separators), enums (declared and undeclared values), views, arrays, structs, and pointers only for procedures in `pointers`. Resizable arrays, `Any`, `Type`, `Code` and procedure values are not generated; a procedure taking one is skipped.
- **Randomness.** Seeded mode uses SplitMix64 from the case seed. Engine mode reads the choices from libFuzzer's input bytes, so its mutations map onto generator decisions.
- **Calling.** The metaprogram emits a thunk per procedure and a case table; `run_cases` (`stdlib/Extensions/Fuzz/runner.jai`) calls them. Whatever a case allocates and doesn't free is released when it ends, so a returned result needs no cleanup and no memory may be kept for a later case. If a signature can't be spelled (variadics, `$constant` parameters), the driver denies that procedure and rebuilds.
- **Failure checks.** A runtime error, a signal, or a timeout (`--timeout`, 60 s) is a crash. Property hooks in `fuzz/stdlib/properties/<Module>.jai` define `fuzz_*` procedures that assert a property such as `base64_decode(base64_encode(x)) == x`. They also cover calls generation can't make, like pointer-and-length pairs.
- **Reproducing.** The harness prints `CASE <proc> <seed> <max_len>` before each call. The driver restarts after a crash, minimizes by retrying the seed with smaller length bounds, and with `--write-regressions` stores `fuzz/regressions/stdlib/<proc>.<seed>.json`. `--replay` prints `fixed` or `STILL FAILS`. Commit the file with the fix.
- **Engine mode.** Builds `engine-<Module>` with `jaic -O0 -sanitize address,fuzzer` (`--opt` changes the level). Corpus is in `fuzz/corpus/stdlib/<Module>/` and crashes in `fuzz/artifacts/stdlib/<Module>/` (both gitignored). Replay a crash with `engine-<Module> --trace --only <case> <file>`. ASan reserves a lot of address space, so run one module at a time on a small machine.
- **Postgres.** Its exports need a connection, so `properties/Postgres.jai` builds one whose reader serves the case's bytes as the server reply and whose writer keeps what the client sends. Hooks cover random, truncated and mutated replies, value decoding, round trips and COPY.
- **Sandbox.** Every `jaic` run goes through `tools/bench/sandbox.py` (no network, writes to scratch). A machine with no sandbox stops the run; on Ubuntu, `sudo apt-get install bubblewrap` installs one. Use `--no-sandbox` when the driver already runs inside a sandbox.

## Opting out

`fuzz/stdlib/targets.json` holds only exceptions and tweaks. A module with no entry is fuzzed with the defaults. An entry is named for a module (`Extensions/Json`) or a glob over module names (`internal/*`, which may only skip). An exact entry wins over a glob.

| Key | Meaning |
| --- | --- |
| `skip` | the whole module is not fuzzed; the value is the reason |
| `deny` | procedure, with the reason it is not fuzzed |
| `pointers`, `nullable` | procedures that may get pointers / null pointers |
| `parameters` | module parameters to import it with, as in `#import`, for a module that requires one |
| `arity` | `{ "proc": N }` passes only the first N arguments |
| `hooks` | property file, relative to `fuzz/stdlib/` |
| `known` | expected precondition failures, reported as `known` |

Each module's run has its own, initially empty user folders (`HOME`, `XDG_CONFIG_HOME`, `APPDATA`), removed after it. Skip a module that touches files elsewhere, the network, processes, windows, threads or global state, that only wraps a native library, or that runs only inside a compile. Deny a procedure whose contract is an assertion on its arguments (a negative size, an index outside the text) or that has side effects, and say which. A procedure with a documented precondition belongs under `deny`; a property hook that draws valid arguments covers it. `check_targets.py` runs in CI and fails on an empty reason or a name that no module or declaration has.

Skipped modules, by reason:

- private implementation under `internal/`, reached through the public module that wraps it;
- foreign bindings and platform APIs (GL, Vulkan, SDL, X11, Windows, POSIX, the codecs written in C);
- windows, input devices, audio and the desktop;
- files, the network, processes, threads and global state;
- compiler and build metaprogram support.

## Scheduled runs

`.github/workflows/fuzz.yml` builds one matrix from the discovered modules (`stdlib_fuzz.py --matrix` prints it, ten modules to a job), so a new module is fuzzed nightly with no edit. Each module gets an engine run (`--time`, set to 120 s unless the `stdlib_seconds` input says otherwise; the option's own default is 60) with ASan, and its corpus is kept between runs as an artifact (two weeks, as for the other targets).

## Stored cases

A seeded finding is stored with `--write-regressions` as `fuzz/regressions/stdlib/<proc>.<seed>.json`, and committed with its fix. The `stdlib-runtime` job of `ci.yml` runs `fuzz.py replay --kind stdlib` (which runs `stdlib_fuzz.py --replay`) in its Linux x64 `suites` shard. It fails when a stored case fails again (`STILL FAILS`), and when a case no longer exists in the harness (`NOT FOUND`: a renamed hook or procedure), because then nothing was checked.

## Property hooks

Modules that parse untrusted input have hooks in `fuzz/stdlib/properties/<Module>.jai`: Json, Csv, Http (HTTP/1, HPACK and HTTP/2 frames), WebSocket, Tls (certificate names and handshakes against damaged records), Archive (reading and extraction), Regex, Gltf, Protobuf, Protobuf_Schema (generated schemas, with no files read), Grpc (framing and payload limits), Toml, Postgres, Image, Deflate, Adpcm, Base64, Hash, String and Unicode. A hook checks that arbitrary bytes do not crash, that two readers (vector and scalar, whole and split input, block scanner and byte reader) agree, and that an encoder's output reads back, for the pointer-and-length entry points generation cannot reach.

## Adding modules and value kinds

- **New module:** nothing to add; run it and sort the first findings into a fix, a `deny` with its reason, or a property hook. Add a `hooks` entry when the module parses input or has an encoder and a decoder.
- **New value kind:** edit `values.jai`; keep `can_fill` and `has_pointer` in step with `fill`. `stdlib/Extensions/Fuzz/tests/generators.jai` checks determinism and bounds.
- **Run by hand:** `jaic -interp <scratch>/harness-<Module>.jai -import_dir stdlib -- --only <proc> --seed N --count 1`.
- Casts check overflow, so generator code uses `cast,trunc`. `#no_abc` procedures die as signals (`exit -11`) rather than diagnostics.

## Options

Harness options: `--seed`, `--count`, `--only`, `--max-len`, `--matrix`. Engine options: `--time`, `--engine-max-len`, `--opt`, `--timeout`. A module that links native libraries (Postgres) needs `JAIC_NATIVE_LIBS` somewhere the sandbox can read.

## Requirements

`jaic` with `-sanitize fuzzer`, LLVM's libFuzzer runtime (Homebrew `llvm` or `libclang-rt`), `stdlib/Extensions/Fuzz`, `tools/bench/sandbox.py`.
"""
import fnmatch
import json
import sys

from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
import stdlib_fuzz as sf
from toolkit.repo import ROOT


def problems(config: dict, modules: list[str]) -> list[str]:
    found = []
    for key, settings in config.items():
        matched = [m for m in modules if fnmatch.fnmatchcase(m, key)]
        if not matched:
            found.append(f'{key}: names no module under stdlib/')
            continue
        if 'allow' in settings:
            found.append(f'{key}: `allow` is gone; list what to leave out under `deny`, with reasons')
        if 'skip' in settings and not str(settings['skip']).strip():
            found.append(f'{key}: skip needs a reason')
        deny = settings.get('deny', {})
        if not isinstance(deny, dict):
            found.append(f'{key}: deny maps each procedure to its reason')
            deny = {}
        hooks = settings.get('hooks')
        if hooks and not (ROOT / 'fuzz/stdlib' / hooks).is_file():
            found.append(f'{key}: hooks file {hooks} does not exist')
        if any(c in key for c in '*?[') and (deny or hooks):
            found.append(f'{key}: a glob entry may only skip modules')
            continue
        if 'skip' in settings:
            continue
        names = set(sf.module_names(key))
        for proc, reason in deny.items():
            if not str(reason).strip():
                found.append(f'{key}.{proc}: deny needs a reason')
            if proc not in names:
                found.append(f'{key}.{proc}: names no declaration of the module')
        for field in ('pointers', 'nullable'):
            for proc in settings.get(field, []):
                if proc not in names:
                    found.append(f'{key}.{proc}: names no declaration of the module ({field})')
        for proc in settings.get('arity', {}):
            if proc not in names:
                found.append(f'{key}.{proc}: names no declaration of the module (arity)')
    return found


def coverage_problems(manifest: dict, compiler: dict, crates: list[str]) -> list[str]:
    """What is wrong with fuzz/coverage.json: a crate with no entry, a missing reason, a target no area lists."""
    known = {*compiler, *manifest['sessions']}
    areas = manifest['areas']
    found = [f'crate {c}: has no entry in fuzz/coverage.json' for c in crates if c not in areas]
    listed = set()
    for area, entry in areas.items():
        if 'exempt' in entry and not str(entry['exempt']).strip():
            found.append(f'{area}: exempt needs a reason')
        for target in entry.get('targets', []):
            listed.add(target)
            if target not in known:
                found.append(f'{area}: names the unknown target {target}')
        if 'stdlib' in entry:
            listed.add('stdlib')
        if not ({'exempt', 'targets', 'stdlib'} & entry.keys()):
            found.append(f'{area}: needs `targets`, `stdlib` or `exempt`')
    found += [f'{t}: no area of fuzz/coverage.json lists it' for t in sorted(known - listed)]
    return found


def workspace_crates() -> list[str]:
    return sorted(p.parent.name for p in (ROOT / 'crates').glob('*/Cargo.toml'))


def main() -> int:
    config = sf.load_config()
    found = problems(config, sf.discover_modules())
    manifest = json.loads((ROOT / 'fuzz/coverage.json').read_text(encoding='utf-8'))
    found += coverage_problems(manifest, json.loads((ROOT / 'fuzz/targets.json').read_text(encoding='utf-8')), workspace_crates())
    for line in found:
        print(line, file=sys.stderr)
    skipped = [m for m in sf.discover_modules() if sf.skip_reason(config, m)]
    print(f'{len(sf.discover_modules()) - len(skipped)} modules fuzzed, {len(skipped)} skipped, {len(found)} problem(s)')
    return 1 if found else 0


if __name__ == '__main__':
    sys.exit(main())
