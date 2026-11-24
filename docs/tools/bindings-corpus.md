# Bindings corpus

Pinned C libraries that `Bindings_Generator` binds, checked struct by struct against clang at each target triple. It catches generator layout bugs that the hand-written C tests do not reach: field offsets, sizes and alignments on 64-bit, 32-bit, 16-bit and bare-metal targets.

## How it works

`tools/corpus/bindings_corpus.py` runs every library in `corpus/bindings/libraries.json` against every triple in the same file:

1. Downloads the archive with `toolkit.download.pinned`, which checks its SHA-256. The tree is extracted once under `~/.cache/jaic/bindings-corpus/trees/`.
2. For each listed header, runs the generator (`tools/corpus/bindings-corpus/generate.jai`) with that header as its one source. The output holds `#assert(size_of(R) == N)`, `align_of` and `offset_of` lines.
3. Runs clang on the same header with `-fdump-record-layouts-complete`, the same triple and the same include paths.
4. Compares every record and field both sides name. Any difference is a `MISMATCH` line.


```bash
JAIC=/path/to/target/debug/jaic PYTHONPATH=tools python3 tools/corpus/bindings_corpus.py
JAIC=... PYTHONPATH=tools python3 tools/corpus/bindings_corpus.py --library lwip --triple avr --json report.json
```

Exit status is 1 on any `MISMATCH` or `ERROR`. Skips do not fail the run.

### Why one source per header

The generator emits the declarations of each source file it is given, not those of the headers it includes. An entry header that `#include`s the others yields nothing, so each listed header is generated and parsed on its own. Headers that need an earlier one (`task.h` needs `FreeRTOS.h`) name it in `prelude`, which becomes a `-include`.

### Matching records

A record with a C tag matches by name. A typedef'd anonymous record has no tag in clang's dump, so it matches the one anonymous record with exactly the same field names. Zero or several candidates leave it unmatched. The report counts unmatched records; they are not checked.

### Sandbox


## Manifest

`corpus/bindings/libraries.json`:

```json
{"id": "littlefs", "url": "https://github.com/littlefs-project/littlefs/archive/refs/tags/v2.9.3.tar.gz",
 "sha256": "9cf2e7db...", "root": "littlefs-2.9.3", "headers": ["lfs.h"], "include": ["."], "triples": {}}
```

- `sha256`: digest of the archive at `url`. A new pin is the digest the download prints, after checking it is the release's own archive.
- `root`: the archive's single top-level directory.
- `headers` and `include`: the sources, and the include directories relative to `root`.
- `config`: a directory under `corpus/bindings/config/` with the configuration headers the library needs (`FreeRTOSConfig.h`, `lwipopts.h`, `tusb_config.h`, `lv_conf.h`, `ffconf.h`, the CMSIS device header).
- `prelude`: headers force-included before each listed one.
- `clang`: extra flags for every triple of the library.
- `triples`: per triple, either `{"skip": "reason"}` or `include` / `clang` additions. A skip needs a reason; the driver rejects a skip without one.

Top level: `triples` maps each triple to its generator `os` (`linux` or `none`) and clang flags (`-ffreestanding` everywhere, `-mmcu=atmega328p` on AVR). `libc` is `corpus/bindings/libc/`.

## The libc shim


## Results

Recorded with the driver at this commit (see the manifest for the pins):

| Library | x86_64 | i686 | thumbv7em | avr | Notes |
|---|---|---|---|---|---|
| littlefs | ok | ok | ok | ok | |
| FatFs R0.15 | ok | ok | ok | ok | |
| FreeRTOS 11.1.0 | ok | ok | ok | ok | Posix port on x86, ARM_CM4F, ATMega323 |
| mbedTLS 3.6.2 | ok | ok | ok | ok | 26 records unmatched |
| nanopb 0.4.9.1 | ok | ok | ok | ok | |
| TinyUSB 0.17.0 | ok | ok | ok | ok | 9-11 records unmatched |
| CMSIS-Core 5.9.0 | skip | skip | ok | skip | Arm-only; see the manifest reasons |
| lwIP 2.2.1 | MISMATCH | MISMATCH | MISMATCH | ok | packed-struct bug, see TODO.md |
| LVGL 9.2.2 | ERROR | ERROR | ERROR | ERROR | generator bug, see TODO.md |

The lwIP mismatch is a generator bug: clang ignores `__attribute__((packed))` written after a struct's closing brace, and the generator emits those structs as packed (`align 1`). The LVGL error is raised for `lv_label.h` alone.

## Change it

- New library: add an entry; put its config headers in `corpus/bindings/config/<id>/`. Run the driver with `--library <id>` and fix the first `ERROR` line it prints.
- New triple: add it to the top-level `triples` with its `os` and flags, then give each library a row (a run or a reason to skip).
- Changing the generator: rerun the driver. A regression shows as a new `MISMATCH` or `ERROR`.
- Tests: `PYTHONPATH=tools python3 -m unittest corpus.test_bindings_corpus` covers the manifest checks, the parsers and the comparison. It needs no network and no jaic.

## Configuration

| Name | Meaning |
|---|---|
| `JAIC` | The jaic that builds `generate.jai`. Use a build of this checkout (`cargo build -p jaic-cli --bin jaic`); the PATH `jaic` may be an older release. |
| `--no-sandbox` | Run the upstream headers without the sandbox. Not for CI. |
| `--json PATH` | Write every cell's result, including unmatched records and mismatches. |

The generator also needs the Bindings_Generator helper library, built by `tools/developer_checks/build_generator_platform.py` (see [development](development.md)).

## Dependencies

- `toolkit.download` (pinned downloads, cache), `corpus.upstream_sandbox` (sandboxing), `toolkit.repo` (paths).
- `stdlib/Bindings_Generator` through `generate.jai`.
- Upstream archives at the URLs in the manifest; nothing else is fetched.
