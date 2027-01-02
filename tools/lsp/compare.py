#!/usr/bin/env python3
"""Language-server comparison over every file `jaic -check` accepts (tools/lsp/compare.py).

Picks the files (stdlib, tests/compiler, examples, the reviewed upstream corpus, jaigen programs),
keeps those `jaic -check` accepts, runs the `lsp_compare` example over them in chunks, then runs each
program whose unreachable regions can hold a statement with a marker there: if the marker prints,
the region was reachable. Findings are compared with `tools/lsp/compare-known.json`; a new one fails.

    python3 tools/lsp/compare.py --sets examples,compiler --jobs 2
    python3 tools/lsp/compare.py --sets upstream            # inside tools/bench/sandbox.py
    python3 tools/lsp/compare.py --sets stdlib --shard 1/4 --out target/lsp-compare

Four checks cover the language server, each with its own section: the comparison with the compiler (every file `jaic -check` accepts), edit replay (real edit sequences against a fresh session), typing sessions (seeded typing, workspace and incremental sessions) and the libFuzzer targets that share their checkers. `tools/fuzz/fuzz.py` runs the libFuzzer targets.

## Language server comparison with the compiler

Checks what the language server answers against what the compiler knows, on every file `jaic -check` accepts: stdlib tests, `tests/compiler`, `examples/`, the reviewed upstream corpus and `jaigen` programs. No expected answers are needed; the compiler's answers on accepted code decide.

```sh
cargo build --release -p jaic-cli -p jai-language-server --example lsp_compare
python3 tools/lsp/compare.py --sets examples,compiler --jobs 2
python3 tools/lsp/compare.py --sets upstream      # sandboxed
python3 tools/lsp/compare.py path/to/file.jai
target/release/examples/lsp_compare --probe 12:8 path/to/file.jai  # one position by hand
```
CI runs it nightly in four shards (`.github/workflows/lsp-compare.yml`). Upstream runs are local only.

### What the comparison runs

`tools/lsp/compare.py` picks files, keeps those `jaic -check` accepts, and passes them in chunks to the `lsp_compare` example (`crates/jai-language-server/examples/lsp_compare.rs` and `lsp_compare/`). It opens each file in a `Session` and prints one JSON report per file.

The session is set up as an editor has it: the nearest `jacket.toml` above the file, plus a `[project] entry` naming the file. So `[lint]` excludes and overrides apply, and lint errors count as errors of check (a) only where the project lints the file. A file whose nearest `jacket.toml` has its own `[project]` table is reported with status `open` and skipped.

| Check | Fails when |
| --- | --- |
| a | accepted code has an error diagnostic, a request errors or hangs, or a region marked unreachable actually runs |
| b | an identifier the compiler resolved has no hover, no definition, or a definition elsewhere than its declaration |
| c | hover, definition or diagnostics change beyond shifted positions after inserting blank lines or running `jaifmt`, or editing a session into that text differs from opening it fresh |
| d | completion after `value.` misses a member the code uses, or a struct literal misses a field |
| e | go to definition on a note that compile-time code read misses one of the places that read it |

- The sessions have no wall-clock check limit (`set_check_time_limit(0.0)`): on a busy machine a limit would cut a check short in different places for each session and show up as differences. The evaluation budget still bounds runaway compile-time code.
- A file that a neighbouring `#load` (beside it or one folder up) reaches, where that loader fails `jaic -check`, is left out: the server checks a loaded file inside the program that loads it, so a negative fixture's support file or the member of a module that is broken on purpose is wrong wherever it is opened.
- A name in a macro or polymorphic body is reached once per instance, and each instance may resolve it to a different declaration (a caller's local, say). The definition check accepts any of them. A parameter that `#bake_arguments` fixed is a constant in the baked copy whose declaration is the argument; the server answers the parameter, so the check only asks for a definition there.
- Blank lines are not inserted below a comment or a `#program_export` line: the docs above belong to the declaration below both.
- A struct literal's type is the one recorded for the expression that ends at its closing brace, so `(Outer.{}).first` does not stand for `Outer.{}`.
- A crashing chunk is rerun file by file. Upstream files run inside the corpus sandbox; cases needing special setup or still pending review are skipped.
- Findings are keyed `path|kind|name` and compared with `tools/lsp/compare-known.json`. A new key fails the run (exit 1); a known key no longer found is printed so it can be removed.

### Adding checks and handling findings

- **New check:** add a finding kind in `crates/jai-language-server/examples/lsp_compare/checks.rs` (or `metamorphic.rs` there for edit-based ones) and gate it on a letter in `--checks`.
- **False positive:** narrow the check. A real server gap that won't be fixed now: run with `--update-known` and commit the new `compare-known.json` lines. It only rewrites keys for the files checked in that run.
- Each comparison process compiles each file several times; keep `--jobs` low.

### Flags

| Flag | Default | Meaning |
| --- | --- | --- |
| `--sets` | `stdlib,compiler,examples,jaigen` | file sets |
| `--jaic`, `--example`, `--jaifmt` | release builds | binaries used |
| `--jaigen N` | 20 | jaigen seeds `0..N` |
| `--shard I/N` | `1/1` | every Nth file from the Ith |
| `--jobs`, `--chunk` | 2, 8 | parallel processes, files per process |
| `--probes` | 300 | identifiers sampled per file |
| `--checks` | `abcde` | which checks run |
| `--timeout`, `--check-timeout` | 120, 60 | seconds per file |
| `--out DIR` | none | write `reports.jsonl` and `summary.json` |
| `--update-known` | off | rewrite `compare-known.json` |
| `--no-sandbox` | off | run upstream unconfined (CI only) |

### Whole projects

`tools/lsp/project_compare.py` opens whole programs the way an editor does and compares the errors the server shows with `jaic -check`. The single-file comparison above opens each file as its own entry; this one keeps the real project shape: a build program that starts workspaces and loads plugins, many `#load`ed files, a `jacket.toml` with its own `[project]`.

```sh
cargo build --release -p jaic-cli -p jai-language-server
python3 tools/lsp/project_compare.py --sets repo --runs 3
python3 tools/lsp/project_compare.py --sets upstream --stress 4   # sandboxed
python3 tools/lsp/project_compare.py --project examples/sitegen --entry main.jai
```
For each project it runs `jaic -check -no_dce -deps` on the entry (the server checks every body of the project's files, so the compiler does too), starts `jailsp` over stdio, opens the workspace folder, the entry and every project file the program read, then pulls diagnostics for each file and for the workspace (pulling again while the server asks for a refresh, or cancels a pull and asks for another try). It takes the server as idle only by what it says after reading the last opened file. Only error diagnostics from the compiler count; lints and `jacket.toml` problems do not. The project's own `jacket.toml` is used when it names the entry; otherwise the entry (and any `-I` folders of a corpus case) is sent as an open `jacket.toml`, as the single-file comparison does.

| Set | Projects |
| --- | --- |
| `repo` | every `jacket.toml` with a `[project]` table under `docs/examples` and `tools/lsp/fixtures`, each `examples/*/main.jai`, and each example or stdlib test source that drives the compiler as a build program |
| `upstream` | reviewed corpus cases with no setup, copy, link or driver and only `-I` arguments, whose program loads at least one other project file; sandboxed as above |

A finding is one of:

| Kind | Meaning |
| --- | --- |
| `lsp-only` | `jaic -check` accepts the program and the server reports an error in one of its files (when the compiler reports an error, the server's further ones are not compared: `jaic` stops at the type checker's first) |
| `jaic-only` | `jaic -check` reports an error on a line where the server reports none |
| `unstable` | the runs of one project differ, on either side |
| `hang` | the server did not answer within `--timeout`; the report holds the request in flight, the thread stacks (`gdb`, `lldb` or `eu-stack` on Linux, `sample` on macOS) and the server's log tail |
| `memory` | the server's resident memory passed `--max-rss` (default 6144 MiB); the report is as for `hang` |
| `crash` | the server exited |
| `lsp-refused` | the server answered a diagnostic pull with a failure that asks for no other try; the report holds its text |
| `jaic-hang` | `jaic -check` did not finish within `--jaic-timeout` |
| `jaic-crash` | `jaic -check` exited with a status other than 0 or 1 |

`--runs N` (default 3) opens each project N times; `--stress K` starts K busy processes first, so threads compete as on a loaded machine. Findings are keyed `entry|kind|file` and compared with `tools/lsp/project-compare-known.json`; a new key fails the run. Reports go to `--out DIR` (`reports.jsonl`, `summary.json`). Other flags: `--sets`, `--shard I/N`, `--jobs`, `--timeout`, `--jaic-timeout`, `--max-rss`, `--only`, `--refresh-rounds`, `--single-files`, `--update-known`, `--no-sandbox` (CI only), `--jaic`, `--jailsp`. `--project DIR --entry FILE` checks one project; add `--import DIR` for each `-I` folder, `--own-toml` when its `jacket.toml` already names the entry, and `--confine` to run it in the sandbox. A Linux machine without `bwrap` cannot run the upstream set.

The nightly workflow runs the `repo` set, three times each under four busy processes, in its `projects` job. The `upstream` set is local only, like the single-file one.

### Related tools

`jaic`, `jai-language-server`'s `Session`, `target/jaifmt`, `tools/differential/jaigen.py`, `tools/corpus/upstream_sandbox.py`. `tools/dev/lsp_partial_edits.py <paths>` is a hand-run companion that runs the `partial_edit_coverage` example once per file with a timeout.

## Language server edit replay

A test runner that applies real edit sequences to one long-lived `Session` and, after every step, compares what it answers with a `Session` opened fresh on the same texts. It guards anything that reuses or patches an earlier compile: kept compiles, last-good answers moved through a `DocMap`, and per-body re-checks.

```sh
cargo nextest run -p jai-language-server --test integration internals::replay::
```
### How a replay compares

`crates/jai-language-server/tests/internals/replay.rs` holds a `Replay`: a project folder, a session over it and the open documents. `set` sends one edit (the changed middle between the common prefix and suffix), `write_disk` changes a file that is not open and reports it, `check` compares digests.

A digest (`jaic::ide::verify::Digest`) is a list of sorted sections:

- the compiler's facts (refs, scopes, calls, expansions, expression types, casts, receivers, fields, member uses, used names) written as what ids name, never as numbers;
- hover and definition answers at every reference the compiler recorded;
- the session's own diagnostics (lints included), hovers and definitions at every identifier of each open document.

`Session::fact_digest` reaches the compile that answers for a document. With `deferred` set the session may not compile for requests, so queries first answer from the last compile through a `DocMap`; `check` then runs the compile (`warm_pending`) and compares.

`check_compile_stage` compares the check findings of the first publication (`Stage::Compile`) with a fresh session's and returns how many programs were compiled to answer it. Its lints are left out: they are the ones last published, moved (`carried_lints`), and a fresh session published none.

`check_round` runs `check_compile_stage`, then the whole round an editor asks for after an edit (`round`): diagnostics with lints, then, with compiles deferred as the server runs, the digest's hovers and definitions plus references and completion at every identifier, signature help in every call, and each document's semantic tokens, inlay hints and code actions. It compares the round with a fresh session's and returns how many programs the session compiled for it. Chain body edits through it to assert they compile nothing; a `check` in between does the same comparison without the count.

Scripts cover typing a statement, flipping `#run`/`#if`/`#insert`, editing a `#load`ed file open and on disk, renaming and retyping declarations, deleting a procedure and restoring it, and undo to the original text.

### Adding edits and facts

- A new kind of edit is a new test: build a `Replay`, call `set` and `check`.
- A new fact worth comparing goes in `facts_digest` (`crates/jaic/src/ide/verify.rs`). Library locations are written as the file alone so editing the library moves nothing.
- `ide_facts_golden::sweep` (ignored) writes the digest of every example and compiler regression program to `JAIC_DIGEST_DIR`. Run it before and after a change that only reorganizes how facts are stored, then `diff -r` the folders. A `#run` that prints a pointer differs between runs by design.

### Related tools

`jaic::ide::verify`, `jai-language-server`'s public `Session`, `test_support`.

## Language server typing sessions

A seeded checker that types into documents the way an editor does and asks the language server the same questions before, during and after, to find answers that get lost, change or contradict a fresh start. Run it after touching `jai-language-server`, the IDE parts of `jaic` (`crates/jaic-syntax/src/parser/ide.rs`, `crates/jaic/src/ide/`) or incremental analysis.

```sh
cargo test -p jai-language-server --test integration typing_session::        # fast slice, fixed seeds
cargo run --release -p jai-language-server --example typing_fuzz -- \\
    --seeds 0..20 --scenarios 6 --diff-every 7 stdlib/Hash/tests/scalars.jai examples/*.jai
python3 tools/fuzz/fuzz.py run lsp_typing --seconds 600       # libFuzzer
```
Run one process at a time; a session compiles the document many times. A failure prints the file, seed, check, the last edits and the text, and exit status is 1. Check d failures are minimized by delta debugging.

### What a session checks

`crates/jai-language-server/examples/support/typing_session.rs` opens real files in a `Session`, records a baseline (diagnostics, semantic tokens, definition and hover at sampled identifiers), then sends incremental edits with rising versions and queries between them. It needs no expected answers, only these checks:

| Check | Verifies |
| --- | --- |
| a | no request panics or runs past the time budget |
| b | outside the edited region, answers equal the baseline mapped through the edits |
| c | back at the original text, everything equals the baseline |
| d | every Nth version equals a fresh `Session` on the same text |
| e | diagnostic ranges are ordered, in bounds and without duplicates |
| f | the server's text equals the checker's copy |
| g | text that lexes has no literal left out of the analysis |
| h | asking the baseline's requests twice gives the same answers |

Every session, the fresh ones too, runs without a wall-clock check limit: a limit hit in one session and not in the other (slow runners, an instrumented fuzz build) would make a check partial in different places and read as a difference. A runaway `#run` is bounded by the evaluation budget and `Config::budget`.

Traffic includes typing one character at a time (with auto-closed brackets), backspacing, retyping, pastes, unclosed brackets closed later, undo to the original, and the same edits in a second open document. The libFuzzer target runs checks a, c, d and e; saved crashes go in `fuzz/regressions/lsp_typing/` and replay in `cargo test`.

### Adding traffic, queries and exemptions

- New edit traffic: a `scenario_*` method on `Rig`, picked in `run_scenario`.
- New query: a `Query` variant (so a failing run can replay it) and a field of `Snapshot`.
- Where choices come from is the `Choices` trait: `Seeded` for tests, the fuzzer's bytes for libFuzzer.
- A fixed failure becomes a test in `crates/jai-language-server/tests/fuzz_regressions.rs` or a fixture under `tests/lsp/typing/`.
- Check b has exemptions where a difference is legitimate (samples at `#run` and `#string` bodies, usage lints, compile-time errors, the procedure header line, hover text inside polymorphic structs). Add a new one to `sample_identifiers`, `usage_lint`, `near_region` or `in_poly_struct`, and check it with a fuzz run without it. Remaining differences are decided by a fresh session (`fresh_agrees`, `fresh_probe_agrees`).

### Incremental equals fresh

A second checker in the same file tree sends edit scenarios and, after each state a scenario names, compares the edited server with one freshly opened on the same texts. It finds edit paths (in-place body and declaration edits, pastes, token splices, rebases, module cache replay) that leave something different from a start from scratch. An exact undo returns to the original text, so the original answers must come back.

```sh
cargo nextest run -p jai-language-server --test integration incremental_fresh::     # fixed seeds
cargo nextest run -p jai-language-server --test incremental_memory                  # retained bytes over edit and undo cycles
cargo run --release -p jai-language-server --example incremental_fuzz -- \\
    --seeds 0..40 --scenarios 6 tests/lsp/incremental/main.jai                      # more seeds
cargo run --release -p jai-language-server --example incremental_fuzz -- \\
    --minutes 120 --list files.txt                                                  # long mode, seeds until the time is up
python3 tools/fuzz/fuzz.py run lsp_incremental --seconds 600      # libFuzzer, also run nightly
```
What is compared, for every open document: diagnostics, semantic tokens, hover and definition at sampled identifiers, document symbols and inlay hints. Inlay hints are skipped while any document has an error, because type hints deliberately survive a syntax error. A document with an unclosed literal is skipped too (see check g above).

Scenarios (`crates/jai-language-server/examples/support/typing_session/incremental_scenarios.rs`), each over a randomly chosen document of the input (the main file, a file it `#load`s, a module it imports):

| Scenario | Edits |
| --- | --- |
| edit, undo, redo | a token replaced or deleted, undone exactly, done again, undone again |
| quick fix | every action offered for a diagnostic (or a token, or the whole file), applied, then undone in reverse |
| move a declaration | cut a whole declaration, paste it between others (in another file or renamed), undo both |
| open a literal | `/*`, `"`, `#string`, `{` or `(` inserted at a token, optionally closed further on, then taken back |
| type through | a few lines typed one character per change, the first opening a brace that stays open, then backspaced |
| several ranges | all uses of a name (or several line ends) in one `didChange`, then the exact reverse |
| replace the file | the whole text replaced by a variant (a declaration dropped, two swapped), then by the original |
| splices | up to four replacements, insertions and swaps at token boundaries, then undone in reverse |
| settings | `jacket.toml` given a lint setting, broken or emptied, then restored |
| declaration edits | with `--declarations` (the only scenario then): copies of declarations under new or the same names, removals, renames, a type changed in a header, one declaration written over another, then undone in reverse; the report counts the declarations replaced in place and the checks again by reason |

Seeds are the repository's own sources: `tests/lsp/incremental/` for the fixed tests; the example takes any `.jai` files (a file's siblings named by `#load` and `#import` open with it). Files of `corpus/upstream` only run inside the `tools/bench` sandbox.

A failure prints the first difference (document, kind, both answers), the edit script shortened by delta debugging (every `Op::Change`, `Op::Replace`, `Op::Settings` and each `Op::Observe` that asked the edited server its questions), and the command that replays the seed. Replay a shortened script by pasting it into a test that calls `checker::replay` (see `breaking_a_loaded_declarations_header_updates_its_uses` in `crates/jai-language-server/tests/incremental_fresh.rs`); a bug that is not fixed yet is saved there as an `#[ignore = "reason"]` test.

`incremental_memory` is a test binary of its own that counts every allocation (`jaic::memory_limit::CountingAllocator`). It runs twelve rounds of a token edit and quick fixes, each with an editor's requests and an exact undo, and requires that the bytes held after the last round stay within 128 KiB of those after the second.

The libFuzzer target `lsp_incremental` takes the document as the first part of its input and the scenario choices as the rest; a saved crash goes in a folder named for the target under `fuzz/regressions/`.

### Options

`Config` in `crates/jai-language-server/examples/support/typing_session.rs`: `scenarios`, `diff_every`, `probes`, `full_probes`, `budget`, `hang`, `outside`, `max_failures`, `deadline`, `declarations_only`. The example takes `--seeds A..B`, `--scenarios N`, `--diff-every N`, `--stdlib DIR`, `--list FILE`. `TYPING_FUZZ_DUMP=DIR` writes each failing document's text to `DIR`.

### Requirements

`jai-language-server` (public `Session` API only) and `jaic`. The libFuzzer target adds `jai-wasm` and `arbitrary`.

## Workspace work

A second checker opens a multi-program workspace on disk with indexing set to all programs, applies edits, saves, reverts, undo, created and deleted files, `jacket.toml` edits, stdlib saves and restarts, and records the work the server did for each step. It finds answers that are right but cost too much: programs re-checked that do not read the changed file, indexing that stalls, an edit that waits.

```sh
cargo test -p jai-language-server --test integration workspace_session::     # fixed seeds, W1 to W6
cargo run --release -p jai-language-server --example workspace_fuzz -- \\
    --generated --seeds 0..20 --steps 40 --fresh-every 10                    # small generated workspaces
cargo run --release -p jai-language-server --example workspace_fuzz -- \\
    --dir examples --only imageview,basics,sum --known                       # fixed steps on a copy of examples/
cargo run --release -p jai-language-server --example workspace_fuzz -- \\
    --dir examples --seeds 0..2 --workers                                    # whole examples/, compiling on workers
```
The workspace is copied to a temporary folder and the stdlib to another, so stdlib saves never touch the repository. `Session::compile_log` (kept only after `record_compile_log(true)`: each record names every file its compile read) lists every program compiled and every body replaced, with the files each read and its seconds; the checker reads it after each step. Without `--workers` compiles run in the idle loop; with it they run on worker threads as in `jailsp`.

| Check | Verifies |
| --- | --- |
| W1 | A change to a file re-checks only the programs whose last compile read it, plus those that name a created or deleted file. Indexing from nothing compiles each program about once. |
| W2 | A save that changes no program text, and a `jacket.toml` comment, re-check nothing. A revert or undo re-checks no more programs than the edits it undoes (the report counts how many came from the cache). |
| W3 | An edited document's diagnostics need at most one program compile and arrive within `latency_factor` times a fresh server's check of that document alone plus `latency_slack`. |
| W4 | Indexing progress begins, only moves forward, ends, finishes in bounded steps, and never advances after more than two compiles without the counts moving. |
| W5 | The errors of every file equal a fresh server's over the same files and open buffers (every `--fresh-every` steps and at the end). |
| W6 | No panic, and no step past `Config::hang` (the process ends with status 112). |

Each seed prints the compiles per kind of step, restores served from the cache, the time to the edited document's diagnostics next to a fresh server's, the startup and restart times and the longest gap between two progress advances. `--no-scope` turns W1 and W2 off and leaves the numbers.

### Corpus projects

`corpus/upstream` is untrusted. The checker parses and checks a copy of the project and runs no linking or program, but a trusted session also evaluates `#run` inside the interpreter's budget, and an untrusted one (`--untrusted`) does not index at all. Run corpus projects only inside the `tools/bench` sandbox, one process at a time, with `--dir corpus/upstream/<project>`.
"""


import argparse
import sys
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from corpus import upstream_manifest, upstream_sandbox
from toolkit.repo import ROOT, cargo_binary, cargo_target_dir, jaifmt_path

SETS = ("stdlib", "compiler", "examples", "upstream", "jaigen")
KNOWN = ROOT / "tools/lsp/compare-known.json"
MARKER = "@@LSP_COMPARE_REACHED@@"
UPSTREAM = ROOT / "corpus/upstream"
# Case keys that change how a case compiles: such a case cannot be opened as a plain file.
UPSTREAM_SPECIAL = ("args", "setup", "copy", "link", "files", "only", "run_after", "disabled")


def rel(path: Path) -> str:
    if path.parent.name == "lsp-compare-jaigen":
        return f"jaigen/{path.name}"  # wherever the target directory is
    try:
        return path.resolve().relative_to(ROOT).as_posix()
    except ValueError:
        return path.as_posix()


def files_of(name: str, generated: Path, jaigen_count: int) -> list[Path]:
    if name == "stdlib":
        return sorted(p for p in (ROOT / "stdlib").rglob("*.jai") if "/tests/" in p.as_posix())
    if name == "compiler":
        skip = ("rejections",)
        return sorted(p for p in (ROOT / "tests/compiler").rglob("*.jai")
                      if not any(part in skip for part in p.relative_to(ROOT / "tests/compiler").parts))
    if name == "examples":
        return sorted((ROOT / "examples").rglob("*.jai"))
    if name == "upstream":
        cases = upstream_manifest.cases(ROOT / "corpus/upstreams.json")
        out = []
        for case in cases:
            if case.get("review") == "pending" or case.get("mode") == "build":
                continue
            if any(key in case for key in UPSTREAM_SPECIAL):
                continue
            path = UPSTREAM / case["path"]
            if path.is_file() and path not in out:
                out.append(path)
        return out
    if name == "jaigen":
        generated.mkdir(parents=True, exist_ok=True)
        out = []
        for seed in range(jaigen_count):
            path = generated / f"jaigen_{seed}.jai"
            if not path.exists():
                subprocess.run([sys.executable, str(ROOT / "tools/differential/jaigen.py"), str(seed),
                                "--out", str(path)], check=True)
            out.append(path)
        return out
    raise SystemExit(f"unknown set {name}")


class Runner:
    """Runs jaic and the example, inside the sandbox for upstream files."""

    def __init__(self, args):
        self.args = args
        self.scratch = Path(tempfile.mkdtemp(prefix="lsp-compare-"))
        self.sandbox = None
        self.sandboxed = False

    def use_sandbox(self):
        if upstream_sandbox.policy(self.args.no_sandbox):
            reads = upstream_sandbox.jaic_reads(str(self.args.jaic), ROOT / "stdlib", UPSTREAM)
            reads += [self.args.example.resolve().parent.parent, self.args.jaifmt.resolve().parent]
            self.sandbox = upstream_sandbox.make_sandbox(reads, [self.scratch])
        self.sandboxed = True

    def run(self, command, timeout, cwd=None):
        command, env = upstream_sandbox.confine(self.sandbox, self.scratch, [str(c) for c in command],
                                                dict(os.environ, JAIC_STDLIB=str(ROOT / "stdlib")))
        try:
            p = subprocess.run(command, capture_output=True, text=True, timeout=timeout, cwd=cwd, env=env,
                               stdin=subprocess.DEVNULL, encoding="utf-8")
            return p.returncode, p.stdout, p.stderr
        except subprocess.TimeoutExpired as e:
            out = e.stdout.decode(errors="replace") if isinstance(e.stdout, bytes) else (e.stdout or "")
            return None, out, "timeout"


def accepted(runner: Runner, path: Path) -> bool:
    code, _, _ = runner.run([runner.args.jaic, path, "-check"], timeout=runner.args.check_timeout, cwd=path.parent)
    return code == 0


LOAD = re.compile(r'#load\s+"([^"]+)"')


def loaders(path: Path) -> list[Path]:
    """The files beside `path`, or one folder up (`tests/compile_fail/support/x.jai` is loaded by
    `tests/compile_fail/y.jai`), that `#load` it."""
    found = []
    for folder in (path.parent, path.parent.parent):
        for other in sorted(folder.glob("*.jai")):
            if other == path:
                continue
            text = other.read_text(errors="replace", encoding="utf-8")
            if any((other.parent / name).resolve() == path.resolve() for name in LOAD.findall(text)):
                found.append(other)
    return found


def only_in_rejected_programs(runner: Runner, path: Path) -> bool:
    """Whether a file that loads `path` fails `jaic -check`. The language server checks a loaded
    file inside the program that loads it, so a file only its rejected loaders reach (a negative
    fixture's support file, the member of a module that is broken on purpose) is wrong wherever it
    is opened, and says nothing about the server."""
    return any(not accepted(runner, loader) for loader in loaders(path))


def compare_chunk(runner: Runner, paths: list[Path]) -> list[dict]:
    """The example's reports for `paths`; a chunk that crashes or hangs is retried file by file."""
    a = runner.args
    command = [a.example, "--jaifmt", a.jaifmt, "--probes", str(a.probes), "--checks", a.checks]
    code, out, err = runner.run(command + [str(p) for p in paths], timeout=a.timeout * len(paths))
    reports = [json.loads(line) for line in out.splitlines() if line.startswith("{")]
    if code in (0, 1) and len(reports) == len(paths):
        return reports
    if len(paths) > 1:
        return [r for p in paths for r in compare_chunk(runner, [p])]
    what = "hang" if code is None else f"exit {code}"
    tail = err.strip().splitlines()[-3:]
    return [{"path": str(paths[0]), "status": "crash", "detail": what,
             "findings": [{"check": "a-crash", "line": 0, "character": 0, "name": what,
                           "detail": " | ".join(tail)}], "dead": [], "counts": {}}]


def reached(runner: Runner, report: dict) -> list[dict]:
    """Runs the program with a marker at the start of each unreachable region that can hold one;
    a marker that prints is a finding. The original must run cleanly first."""
    path = Path(report["path"])
    probes = [d for d in report["dead"] if d.get("probe") is not None]
    if not probes or runner.sandboxed:
        return []
    code, _, _ = runner.run([runner.args.jaic, path, "-interp"], timeout=runner.args.check_timeout, cwd=path.parent)
    if code != 0:
        return []
    text = path.read_text(encoding="utf-8")
    data = text.encode()
    findings = []
    for d in probes:
        at = len(data[: d["probe"]].decode(errors="replace"))
        marked = text[:at] + f' write_string("{MARKER}\\n"); ' + text[at:]
        probe = path.with_name(f".{path.stem}.lsp-compare-probe.jai")
        try:
            probe.write_text(marked, encoding="utf-8")
            code, out, _ = runner.run([runner.args.jaic, probe, "-interp"], timeout=runner.args.check_timeout,
                                      cwd=path.parent)
        finally:
            probe.unlink(missing_ok=True)
        if MARKER in out:
            findings.append({"check": "a-dead-ran", "line": d["line"], "character": 0, "name": "",
                             "detail": d["text"][:80]})
    return findings


def key(path: str, finding: dict) -> str:
    return f"{rel(Path(path))}|{finding['check']}|{finding['name']}"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--sets", default="stdlib,compiler,examples,jaigen", help=f"comma list of {', '.join(SETS)}")
    ap.add_argument("--jaic", type=Path, default=cargo_binary("jaic", "release"))
    ap.add_argument("--example", type=Path, default=cargo_binary("examples/lsp_compare", "release"))
    ap.add_argument("--jaifmt", type=Path, default=jaifmt_path())
    ap.add_argument("--jaigen", type=int, default=20, help="jaigen programs (seeds 0..N)")
    ap.add_argument("--shard", default="1/1", help="I/N: every Nth file from the I-th")
    ap.add_argument("--jobs", type=int, default=2)
    ap.add_argument("--chunk", type=int, default=8)
    ap.add_argument("--probes", type=int, default=300)
    ap.add_argument("--checks", default="abcde")
    ap.add_argument("--timeout", type=int, default=120, help="seconds per file")
    ap.add_argument("--check-timeout", type=int, default=60)
    ap.add_argument("--out", type=Path, help="write reports.jsonl and summary.json here")
    ap.add_argument("--update-known", action="store_true", help="rewrite compare-known.json with what was found")
    ap.add_argument("--no-sandbox", action="store_true", help="run upstream files unconfined (CI only)")
    ap.add_argument("files", nargs="*", type=Path, help="check these files instead of the sets")
    a = ap.parse_args()
    a.jaic, a.example, a.jaifmt = a.jaic.resolve(), a.example.resolve(), a.jaifmt.resolve()
    for tool in (a.jaic, a.example, a.jaifmt):
        if not tool.exists():
            raise SystemExit(f"missing {tool}")
    index, count = (int(x) for x in a.shard.split("/"))
    sets = [s for s in a.sets.split(",") if s]
    generated = cargo_target_dir() / "lsp-compare-jaigen"
    groups = {"files": [p.resolve() for p in a.files]} if a.files else {s: files_of(s, generated, a.jaigen) for s in sets}

    reports = []
    for name, paths in groups.items():
        paths = paths[index - 1::count]
        runner = Runner(a)
        if name == "upstream":
            runner.use_sandbox()
        with concurrent.futures.ThreadPoolExecutor(a.jobs) as pool:
            ok = [p for p, good in zip(paths, pool.map(lambda p: accepted(runner, p), paths)) if good]
            print(f"{name}: {len(ok)} of {len(paths)} files pass jaic -check", flush=True)
            alone = [p for p, only in zip(ok, pool.map(lambda p: only_in_rejected_programs(runner, p), ok)) if only]
            ok = [p for p in ok if p not in alone]
            print(f"{name}: left out {len(alone)} loaded by programs that fail jaic -check", flush=True)
            chunks = [ok[i:i + a.chunk] for i in range(0, len(ok), a.chunk)]
            for chunk_reports in pool.map(lambda c: compare_chunk(runner, c), chunks):
                for r in chunk_reports:
                    r["findings"] += reached(runner, r)
                    r["set"] = name
                    reports.append(r)
        shutil.rmtree(runner.scratch, ignore_errors=True)

    known = set(json.loads(KNOWN.read_text(encoding="utf-8"))) if KNOWN.exists() else set()
    found = {key(r["path"], f): (r, f) for r in reports for f in r["findings"]}
    new = sorted(k for k in found if k not in known)
    checked = [rel(Path(r["path"])) for r in reports]
    stale = sorted(k for k in known if k.split("|")[0] in checked and k not in found)
    for k in new:
        r, f = found[k]
        print(f"NEW {rel(Path(r['path']))}:{f['line']}:{f['character']} {f['check']} {f['name']}: {f['detail'][:300]}")
    for k in stale:
        print(f"no longer found (remove from compare-known.json): {k}")
    statuses = {}
    for r in reports:
        statuses[r["status"]] = statuses.get(r["status"], 0) + 1
    by_check = {}
    for k in found:
        c = k.split("|")[1]
        by_check[c] = by_check.get(c, 0) + 1
    summary = {"files": len(reports), "statuses": statuses, "findings": by_check, "new": len(new), "stale": len(stale)}
    print(json.dumps(summary))
    if a.out:
        a.out.mkdir(parents=True, exist_ok=True)
        with open(a.out / "reports.jsonl", "w", encoding="utf-8") as f:
            for r in reports:
                f.write(json.dumps(r) + "\n")
        (a.out / "summary.json").write_text(json.dumps(summary, indent=1), encoding="utf-8")
    if a.update_known:
        keep = {k for k in known if k.split("|")[0] not in checked}
        KNOWN.write_text(json.dumps(sorted(keep | set(found)), indent=1) + "\n", encoding="utf-8")
    return 1 if new else 0


if __name__ == "__main__":
    sys.exit(main())
