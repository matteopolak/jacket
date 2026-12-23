#!/usr/bin/env python3
"""Metamorphic testing: change a program in a way that must not change its result, and compare.

Usage: tools/differential/jaic_meta.py --jaic PATH [--seed N] [--rounds N] [--transforms a,b] [--filter TEXT]
                                        [--build FLAGS]
                                        [--jobs N] [--shard K/N] [--time-budget SECONDS] [--out DIR] [--no-reduce] SET...
Sets: positive, negative (tests/corpus), regressions, semantics (tests/compiler), examples, gen:SEED:COUNT
(tools/differential/jaigen.py programs), upstream:COUNT[:SEED] (a seeded sample of the reviewed upstream
corpus, every compile inside the upstream sandbox), or file paths.

For each program the tool compiles the original with `jaic -check`, applies each transformation of
tools/differential/metamorph.py (and one stack of several) with a seed, compiles the result and compares:
exit status, diagnostics (positions mapped back to the original), compile-time output and, for programs
that run, the output of `jaic -interp` (with `--build`, of the program built with those flags). A mismatch is confirmed once more, reduced to a small program and
saved under --out. Exit status 1 when a confirmed mismatch is found.

This tool changes a program in a way the language says must not change its result, compiles both, and fails when the results differ. It needs no expected output. It finds bugs that depend on the order declarations are resolved in, and caches that answer from the wrong place.

```sh
python3 tools/differential/jaic_meta.py --jaic target/debug/jaic positive negative regressions semantics examples
python3 tools/differential/jaic_meta.py --jaic target/debug/jaic --transforms shuffle,split gen:1:200
python3 tools/differential/jaic_meta.py --jaic target/release/jaic upstream:60 --seed 7
python3 tools/differential/jaic_meta.py --jaic target/debug/jaic path/to/program.jai
```
## What is compared

Every program is compiled with `jaic -check` unchanged and once per variant. A program that runs (generated programs, corpus programs with a recorded result, regressions that print) is also run with `jaic -interp`.

| Compared | Rule |
| --- | --- |
| exit status, crash, timeout | equal |
| diagnostics | equal after mapping every position back to the original file and line, and renamed locals back to their names |
| compile-time output | equal; as a set of lines when declarations moved |
| run output and status | equal, unless the program prints its own source location and lines moved |

The compiler reports the first error it finds, and which one is first follows the order of the source. When declarations moved and the program does not compile, a different first error is listed as soft and does not fail the run. A different exit status always fails.

A mismatch is repeated once. One that does not repeat is listed as flaky. A confirmed one is reduced and saved.

## Transformations

Each one is listed with the reason it cannot change the result. `rename_locals`, `comments`, `wrap_if` and `add_unused` keep every original line and column where it was, so diagnostics compare exactly, in order.

| Name | Change | Why the result stays |
| --- | --- | --- |
| `shuffle` | Permute the top-level declarations, imports and loads of a file. A scope directive (`#scope_file` and friends) ends a group: names stay between the same directives. A comment directly above a declaration moves with it. | Top-level declarations are not processed in source order, and a declaration may depend on one in any file Where an import or load appears does not matter. |
| `split` | Move some declarations into new files the original `#load`s. Skipped for a file with scope directives. | The same rule across files, and a file is loaded once wherever the `#load` is. Imports are visible to the whole program, so the original keeps them. |
| `build_string` | Move some declarations (not `main`) into a string, and compile through a build program that adds the string with `add_build_string` when the compiler sends the first file message (`FILE`), the first typechecked message (`TYPECHECKED`) or the `TYPECHECKED_ALL_WE_CAN` phase. The control is the same build program adding nothing. Skipped for programs with a metaprogram of their own, and for programs with a top-level `#if` condition, which needs its names when it is reached. | A name nobody declares yet waits while a metaprogram can still add code, up to the phase message; declarations resolve out of order. |
| `wrap_if` | Wrap neighbouring top-level declarations in `#if true { }`, one or two deep. | A static if has no scope of its own: its declarations belong to the enclosing scope. |
| `add_unused` | Add unused procedures, structs, enums, constants, polymorphic procedures that are never instantiated, and named imports of stdlib modules (`name :: #import "Math";`), under names that occur nowhere in the program. | Nothing refers to them and they clash with nothing; a named import adds no unqualified names, and repeated imports are deduplicated. |
| `rename_locals` | Rename local variables and loop variables to names of the same length, so columns stay put. | A local is only seen inside its scope. Only locals whose every use is a plain use inside the declaration's scope are renamed; procedures with `#insert`, `#code`, backticks, `using`, macros or types declared inside are left alone, as are names used as members, named arguments or literal fields. |
| `comments` | Insert blank lines, `//` comments and `/* */` comments between lines, never inside a string, here-string or comment. | White space and comments are not tokens. |

Several can be stacked in one variant (`--stack`); `build_string` is applied last.

Not used:

- Reordering struct members. Layout is observable through `size_of`, offsets, `#as`, `using`, positional literals, foreign structs and `Type_Info`, and which of those a program uses cannot be told from the text with enough certainty.
- Renaming parameters, members or top-level names. Callers can name arguments, and other files can use the names.
- Anything that adds code after `TYPECHECKED_ALL_WE_CAN`, which the language does not promise to accept.

Programs that print `#location`, `#line`, `#file`, `#filepath` or a stack trace are compared by diagnostics and status only after a transformation that moves lines.

## Inputs

| Set | Programs |
| --- | --- |
| `positive`, `negative` | `tests/corpus`; the positive ones that record a result also run |
| `regressions`, `semantics` | `tests/compiler`; regressions that print also run |
| `examples` | `examples/` entry points, compile only |
| `gen:SEED:COUNT` | `tools/differential/jaigen.py` programs, which run |
| `upstream:COUNT[:SEED]` | a seeded sample of the reviewed upstream corpus, compile only |
| a `.jai` path | that program; it runs |

Each variant is built in a scratch directory that hard-links the program's folder (the folder `../` loads reach, if more). The reviewed upstream programs run in the same sandbox as `jaic_sweep.py upstream`: no network, writes only to the scratch directory; a platform without a sandbox refuses them.

## Reduction

A confirmed mismatch is reduced with the passes of `jaic_reduce.py` (`shrink`): the original program loses lines and blocks while the same transformations with the same seed still produce the same kind of difference. The original and the variant are saved under `--out` (default `target/metamorphic/<case>-<transformations>/`) as `original/` and `variant/`, with `case.json` (the seed, the transformations and the command to compile each). Compile `original/` and `variant/` with `jaic -check`; the results should agree. `--no-reduce` skips this, `--reduce-runs` limits the compiler runs one reduction may use.

## Options

`--seed` (every random choice), `--rounds` (variants per transformation and program), `--transforms`, `--stack`, `--filter`, `--jobs`, `--shard K/N`, `--time-budget SECONDS`, `--summary FILE`, `--json FILE`, `--out`. Exit status 1 when a confirmed mismatch is found.

CI runs it nightly in `differential.yml` (the `metamorphic` job, sharded), with the seed derived from the date so each night tries other choices, and writes the table of mismatches to the run summary. A failing run uploads the reduced cases.

## Tests

`tools/differential/test_metamorph.py` covers the lexer, the layout, every transformation (including that each kept line comes from the original line it claims), diagnostic mapping and the comparison rules:

```sh
python3 tools/run_tests.py -p tools/differential/test_metamorph.py
```
A new transformation goes in `tools/differential/metamorph.py` with `@transform("name")`, a row in the table above that says why it cannot change the result, and tests.
"""
from __future__ import annotations

import argparse
import json
import os
import random
import re
import shutil
import sys
import tempfile
import threading
import traceback
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.cli import add_jaic_argument
from toolkit.repo import ROOT
from stdlib.stdlib_runtime import shard, take_shard

from differential import jaic_sweep as sweep
from differential import metamorph as meta
from differential import jaic_reduce

TIMEOUT = 120
MEMORY_GIB = 3


@dataclass
class Input:
    """A program to transform: the directory that holds it, the entry file below it, and how to run it."""
    id: str
    root: Path
    entry: str
    args: list = field(default_factory=list)
    run: bool = False  # also compare what `jaic -interp` prints
    rootname: str = "root"
    links: dict = field(default_factory=dict)  # name -> target, linked beside the copy of the root
    confined: bool = False  # an upstream program: every compile runs in the corpus sandbox

    def program(self) -> meta.Program:
        return meta.Program(self.root, self.entry)


def climb(path: Path) -> int:
    """How many directories above its own folder the program reaches with `../` in `#load` and `#import`."""
    program = meta.Program(path.parent, path.name)
    most = 0
    for rel in program.project_files():
        for m in re.finditer(r'#(?:load|import)[^"\n]*"((?:\.\./)+)', program.read(rel)):
            most = max(most, m.group(1).count("../"))
    return most


def make_input(cid: str, path: Path, *, run=False, args=(), **extra) -> Input:
    """An input for the program at `path`; its root reaches as far up as the program's `../` paths do."""
    path = path.resolve()
    up = climb(path)
    root = path.parent
    for _ in range(up):
        root = root.parent
    return Input(cid, root, path.relative_to(root).as_posix(), list(args), run, **extra)


# The sets of programs

def corpus_inputs(kind: str):
    manifest = json.loads((ROOT / "tests/corpus/manifest.json").read_text(encoding="utf-8"))
    for c in manifest["cases"]:
        negative = c.get("kind") == "negative"
        if negative != (kind == "negative") or "disabled" in c:
            continue
        path = ROOT / "tests/corpus" / c["source"]
        yield make_input(f"{kind}/{c['id']}", path, run=not negative and "runtime" in c and not sweep.opens_windows(path))


def regression_inputs():
    from stdlib.stdlib_test_catalog import validated_entries, unavailable_reason, disabled_reason
    from stdlib.stdlib_runtime import host_platform

    for c in validated_entries():
        if c["family"] != "compiler" or disabled_reason(c) or unavailable_reason(c, "interp", host_platform()):
            continue
        runs = (c.get("mode") != "check-fail" and "error_contains" not in c and not c.get("source_check_only")
                and not c.get("requires_display") and not sweep.opens_windows(c["path"]))
        yield make_input(f"regressions/{c['id']}", c["path"], run=runs)


def semantics_inputs():
    for p in sorted((ROOT / "tests/compiler/semantics").glob("*.jai")):
        yield make_input(f"semantics/{p.stem}", p)


def example_inputs():
    cases = json.loads((ROOT / "tests/corpus/examples.json").read_text(encoding="utf-8"))["cases"]
    for c in cases:
        yield make_input(f"examples/{c['id']}", ROOT / c["directory"] / c["main"])


def generated_inputs(seed: int, count: int, work: Path):
    import jaigen

    for s in range(seed, seed + count):
        d = work / f"gen-{s}"
        d.mkdir(parents=True, exist_ok=True)
        (d / "main.jai").write_text(jaigen.generate(s, 0.7), encoding="utf-8")
        yield make_input(f"gen/{s}", d / "main.jai", run=True)


def upstream_inputs(count: int, seed: int, jaic: Path):
    """A seeded sample of the reviewed upstream cases that need nothing but their own folder, each
    compiled inside the sandbox. Raises SystemExit when the platform has none."""
    from corpus import upstream_manifest, select_upstream_cases
    from corpus import upstream_sandbox as usb
    from repo_output import upstream_root

    root = upstream_root()
    try:
        confined = usb.policy(False)
    except usb.Unsandboxed as error:
        sys.exit(f"jaic_meta: {error}")
    if confined:
        os.environ.setdefault("JAIC_STDLIB", str(ROOT / "stdlib"))
        sweep.SANDBOX = {"reads": sweep.sandbox_reads(jaic, os.environ["JAIC_STDLIB"], root)}
    sweep.UPSTREAM = root
    cases = [c for c in upstream_manifest.cases(sweep.UPSTREAM_CASES)
             if "disabled" not in c and not select_upstream_cases.pending(c) and c["mode"] in ("check", "run")
             and not c.get("files") and not c.get("setup") and not c.get("run_after") and not c.get("copy")
             and (root / c["path"].split("/")[0]).is_dir() and (root / c["path"]).is_file()]
    seen, unique = set(), []
    for c in sorted(cases, key=lambda c: c["id"]):
        if c["path"] not in seen:  # several cases share an entry point
            seen.add(c["path"])
            unique.append(c)
    random.Random(seed).shuffle(unique)
    for c in unique[:count]:
        repo = c["path"].split("/")[0]
        path = root / c["path"]
        # The project's folder is copied; its siblings are linked beside the copy, so `../` reaches them.
        inp = Input(f"upstream/{c['id']}", root / repo, path.relative_to(root / repo).as_posix(), list(c.get("args", [])),
                    rootname=repo, confined=True)
        inp.links = {p.name: p for p in root.iterdir() if p.is_dir() and p.name != repo and not p.name.startswith(".")}
        yield inp


def collect(names, work: Path, jaic: Path, upstream_seed: int):
    for name in names:
        if name in ("positive", "negative"):
            yield from corpus_inputs(name)
        elif name == "regressions":
            yield from regression_inputs()
        elif name == "semantics":
            yield from semantics_inputs()
        elif name == "examples":
            yield from example_inputs()
        elif name.startswith("gen:"):
            _, seed, *count = name.split(":")
            yield from generated_inputs(int(seed), int(count[0]) if count else 1, work / "programs")
        elif name.startswith("upstream:"):
            _, count, *seed = name.split(":")
            yield from upstream_inputs(int(count), int(seed[0]) if seed else upstream_seed, jaic)
        else:
            p = Path(name).resolve()
            if p.suffix != ".jai":
                sys.exit(f"jaic_meta: unknown set `{name}`")
            yield make_input(p.stem, p, run=True)


# Running one program

def link_or_copy(src: str, dst: str):
    try:
        os.link(src, dst)
    except OSError:
        shutil.copy2(src, dst)


def materialize(inp: Input, program: meta.Program, dest: Path) -> tuple[Path, Path]:
    """Write the program under `dest`: the root's files (hard links), the edited and added files, the build
    program for `build_string`, and links to what the input shares. Returns (root copy, entry path)."""
    top = dest / inp.rootname
    shutil.copytree(inp.root, top, symlinks=True, copy_function=link_or_copy, ignore=shutil.ignore_patterns(".git"))
    for rel, text in program.files.items():
        target = top / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.unlink(missing_ok=True)
        target.write_text(text, errors="surrogateescape", encoding="utf-8")
    entry = program.entry
    if program.harness is not None:
        (top / meta.HARNESS_FILE).write_text(meta.harness_source(program.entry, program.harness), encoding="utf-8")
        entry = meta.HARNESS_FILE
    for name, target in inp.links.items():
        link = dest / name
        if not link.exists():
            link.symlink_to(target, target_is_directory=True)
    return top, top / entry


class Runner:
    def __init__(self, jaic: Path, timeout=TIMEOUT, build: list[str] | None = None):
        self.jaic, self.timeout = jaic.resolve(), timeout
        # The flags that build a program that runs, in place of interpreting it (`--build`).
        self.build = build
        self.limit = int(MEMORY_GIB * 2**30)
        self.local = threading.local()
        self.runs = 0
        self.lock = threading.Lock()

    def command(self, inp: Input, flags, entry: Path, dest: Path, executable: list[str] | None = None):
        """(exit code, stdout, stderr) of jaic on `entry`, or of `executable` there; upstream programs run in
        the corpus sandbox, which may write only to `dest` and a scratch folder."""
        box = None
        if inp.confined and sweep.SANDBOX:
            from corpus import upstream_sandbox as usb

            scratch = usb.scratch_dir(re.sub(r"[^A-Za-z0-9_-]", "_", inp.id)[:40])
            writes = [scratch, dest]
            box = (usb.make_sandbox([*sweep.SANDBOX["reads"], *writes], writes), scratch)
        sweep._case.box = box
        try:
            command = executable or [str(self.jaic), entry.name, *flags, *inp.args]
            out, err, code = sweep.run_limited(command, entry.parent, self.timeout, self.limit, jaic=not executable)
        finally:
            sweep._case.box = None
            if box:
                box[0].close()
                shutil.rmtree(box[1], ignore_errors=True)
        with self.lock:
            self.runs += 1
        return code, out, err

    def built_run(self, inp: Input, entry: Path, dest: Path):
        """The program built with `self.build` and run: a WASI module under node, else the executable. A
        build that fails, or writes nothing, is the result."""
        wasm = any("wasm" in flag for flag in self.build)
        exe = dest / ("meta.wasm" if wasm else "meta.out")
        # Program arguments follow `--`; the ones before it are the compiler's.
        split = inp.args.index("--") if "--" in inp.args else len(inp.args)
        flags = [*self.build, "-quiet", "-no_color", "-exe", str(exe)]
        code, out, err = self.command(inp, flags, entry, dest)
        if code != 0 or not exe.exists():
            return code, out, err
        run = ["node", "--no-warnings", str(ROOT / "tools/wasi_run.ts"), str(exe)] if wasm else [str(exe)]
        return self.command(inp, [], entry, dest, [*run, *inp.args[split + 1:]])

    def evaluate(self, inp: Input, program: meta.Program, run: bool):
        """(check digest, run digest or None) of the program, compiled in a fresh directory."""
        with tempfile.TemporaryDirectory(prefix="jaic_meta-") as scratch:
            dest = Path(scratch)
            top, entry = materialize(inp, program, dest)
            normalize = normalizer(dest, top, entry.parent)
            code, out, err = self.command(inp, ["-check", "-no_color"], entry, dest)
            if code == -1:
                code = "timeout" if err == "timeout" else "memory"
            out, err = scrub(out, dest), scrub(err, dest)
            checked = meta.digest(program, code, out, err, normalize, run=False)
            if not run or checked.status != "exit 0":
                return checked, None
            if self.build is None:
                code, out, err = self.command(inp, ["-interp", "-no_workspace_output", "-no_color"], entry, dest)
            else:
                code, out, err = self.built_run(inp, entry, dest)
            if code == -1:
                code = "timeout" if err == "timeout" else "memory"
            out, err = scrub(out, dest), scrub(err, dest)
            return checked, meta.digest(program, code, out, err, normalize, run=True)


def scrub(text: str, dest: Path) -> str:
    """`text` with the scratch directory (which differs from run to run) written as `<scratch>`."""
    for form in sorted({str(dest), str(dest.resolve())}, key=len, reverse=True):
        text = text.replace(form, "<scratch>")
    return text


def normalizer(dest: Path, top: Path, cwd: Path):
    """A function from a path as the compiler prints it to one that reads the same for every copy."""
    roots = [(top, ""), (top.resolve(), ""), (dest, "<scratch>/"), (dest.resolve(), "<scratch>/")]

    def normalize(path: str) -> str:
        if meta.STRING_FILE.fullmatch(path):
            return path
        # Output is scrubbed (`scrub`) before it is read; a run-time error on Windows keeps its `\\` separators.
        if path.startswith(("<scratch>/", "<scratch>\\")):
            path = str(dest / path[len("<scratch>/"):].replace("\\", "/"))
        p = Path(path) if os.path.isabs(path) else Path(os.path.normpath(cwd / path))
        for base, prefix in roots:
            try:
                return prefix + p.relative_to(base).as_posix()
            except ValueError:
                continue
        return str(p)
    return normalize


# Comparing and reducing

@dataclass
class Mismatch:
    case: str
    label: str
    seed: str
    kind: str
    detail: str
    hard: bool
    flaky: bool = False
    saved: str = ""


def rng_for(seed: int, cid: str, label: str, round_: int) -> random.Random:
    return random.Random(f"{seed}:{cid}:{label}:{round_}")


def specs(chosen: list[str], stack: int, rng: random.Random, rounds: int):
    """(label, transformations) to try per round: each one alone, then `stack` random ones together."""
    for r in range(rounds):
        for name in chosen:
            yield name, [name], r
        if stack > 1 and len(chosen) > 1:
            yield "stack", rng.sample(chosen, min(stack, len(chosen))), r


class Session:
    def __init__(self, a, runner: Runner, modules):
        self.a, self.runner, self.modules = a, runner, modules
        self.lock = threading.Lock()
        self.mismatches: list[Mismatch] = []
        self.tried: dict = {}
        self.inapplicable: dict = {}
        self.base_failed = 0
        self.unstable: list[str] = []
        self.inputs = 0
        self.reduced = 0

    def count(self, table, key):
        with self.lock:
            table[key] = table.get(key, 0) + 1

    def check_input(self, inp: Input, deadline):
        base_program = inp.program()
        text = base_program.read(inp.entry)
        base = self.runner.evaluate(inp, base_program, inp.run)
        if base[0].status in ("timeout", "memory"):
            with self.lock:
                self.base_failed += 1
            return
        again = self.runner.evaluate(inp, base_program, inp.run)
        if meta.differences(base[0], again[0], base_program, run=False) or (
                base[1] is not None and again[1] is not None and meta.differences(base[1], again[1], base_program, run=True)):
            # The program itself does not give one result twice (it prints an address, say): nothing to compare.
            with self.lock:
                self.unstable.append(inp.id)
            return
        with self.lock:
            self.inputs += 1
        controls = {}
        stack_rng = rng_for(self.a.seed, inp.id, "stack", 0)
        for label, names, round_ in specs(self.a.chosen, self.a.stack, stack_rng, self.a.rounds):
            if deadline and time.monotonic() > deadline:
                return
            rng = rng_for(self.a.seed, inp.id, label, round_)
            variant = meta.apply(base_program, names, rng, self.modules)
            if variant is None:
                self.count(self.inapplicable, label)
                continue
            if variant.harness is not None and base[0].status != "exit 0":
                # A program that fails before the build program adds its string cannot take it any more.
                self.count(self.inapplicable, label)
                continue
            self.count(self.tried, label)
            if variant.harness is not None:
                if "control" not in controls:
                    control = meta.Program(inp.root, inp.entry, harness=meta.Harness())
                    controls["control"] = (control, self.runner.evaluate(inp, control, inp.run))
                reference_program, reference = controls["control"]
            else:
                reference_program, reference = base_program, base
            seed = f"{self.a.seed}:{inp.id}:{label}:{round_}"
            found = compare(self.runner, inp, reference, variant, text)
            for kind, detail, hard in found:
                again = self.confirm(inp, reference_program, reference, variant, text, kind)
                mismatch = Mismatch(inp.id, variant_label(variant), seed, kind, detail, hard, flaky=not again)
                with self.lock:
                    self.mismatches.append(mismatch)
                if again and hard and not self.a.no_reduce:
                    self.reduce(inp, names, seed, rng_for(self.a.seed, inp.id, label, round_), kind, mismatch)

    def confirm(self, inp, reference_program, reference, variant, text, kind) -> bool:
        """Whether the mismatch of `kind` happens again, with both programs recompiled."""
        again_reference = self.runner.evaluate(inp, reference_program, inp.run)
        again = compare(self.runner, inp, again_reference, variant, text)
        return any(k == kind for k, _, _ in again)

    def reduce(self, inp, names, seed, rng, kind, mismatch):
        out = self.a.out / re.sub(r"[^A-Za-z0-9_.+-]", "_", f"{inp.id}-{mismatch.label}")
        try:
            saved = reduce_mismatch(self.runner, inp, names, seed, kind, self.modules, out, self.a.reduce_runs)
        except Exception as error:  # a reduction that fails must not hide the mismatch
            mismatch.saved = f"reduction failed: {error!r}"
            return
        mismatch.saved = str(saved)
        with self.lock:
            self.reduced += 1


def compare(runner: Runner, inp: Input, reference, variant: meta.Program, text: str):
    """(class, detail, hard) for each difference between the reference's result and the variant's."""
    checked, ran = runner.evaluate(inp, variant, reference[1] is not None)
    found = meta.differences(reference[0], checked, variant, run=False)
    if reference[1] is not None and ran is not None and meta.run_comparable(variant, text):
        found += meta.differences(reference[1], ran, variant, run=True)
    elif reference[1] is not None and ran is None and checked.status == "exit 0":
        found.append(("status", "the run did not start", True))
    return found


def variant_label(program: meta.Program) -> str:
    return "+".join(program.applied)


def reduce_mismatch(runner: Runner, inp: Input, names, seed, kind, modules, out: Path, max_runs: int) -> Path:
    """Shrink the original program (one file at a time) while the same transformations, with the same seed,
    still make the result differ in the same way. Saves both programs and a description."""
    base0 = inp.program()
    files = sorted(base0.project_files(), key=lambda f: -len(base0.read(f)))
    texts = {f: base0.read(f) for f in files}
    runs = [0]

    def shows(current: dict) -> bool:
        if runs[0] >= max_runs:
            return False
        original = meta.Program(inp.root, inp.entry, files=dict(current))
        variant = meta.apply(original, names, random.Random(seed), modules)
        if variant is None:
            return False
        runs[0] += 2
        if variant.harness is not None:
            original = meta.Program(inp.root, inp.entry, files=dict(current), harness=meta.Harness())
        ref = runner.evaluate(inp, original, inp.run)
        if ref[0].status in ("timeout", "memory"):
            return False
        text = original.read(inp.entry)
        found = compare(runner, inp, ref, variant, text)
        return any(k == kind and h for k, _, h in found)

    for rel in files:
        def keeps(lines, rel=rel):
            return shows({**texts, rel: "\n".join(lines) + "\n"})
        if not keeps(texts[rel].splitlines()):
            if rel == files[0]:
                break
            continue
        small = jaic_reduce.shrink(texts[rel].splitlines(), keeps)
        texts[rel] = "\n".join(small) + "\n"
    original = meta.Program(inp.root, inp.entry, files=dict(texts))
    variant = meta.apply(original, names, random.Random(seed), modules)
    out.mkdir(parents=True, exist_ok=True)
    for label, program in (("original", original), ("variant", variant)):
        if program is None:
            continue
        folder = out / label
        shutil.rmtree(folder, ignore_errors=True)
        with tempfile.TemporaryDirectory(prefix="jaic_meta-save-") as scratch:
            top, entry = materialize(inp, program, Path(scratch))
            keep = {}
            for rel in program.project_files() + ([meta.HARNESS_FILE] if program.harness else []):
                keep[rel] = (top / rel).read_text(errors="surrogateescape", encoding="utf-8")
            for rel, text in keep.items():
                (folder / rel).parent.mkdir(parents=True, exist_ok=True)
                (folder / rel).write_text(text, errors="surrogateescape", encoding="utf-8")
    note = {"case": inp.id, "seed": seed, "transformations": names, "kind": kind, "entry": inp.entry,
            "compile": f"jaic -check -no_color {inp.entry}  (in original/ and in variant/; the result must be the same)",
            "variant_entry": meta.HARNESS_FILE if variant is not None and variant.harness else inp.entry}
    (out / "case.json").write_text(json.dumps(note, indent=1), encoding="utf-8")
    return out



def available_modules() -> tuple:
    stdlib = Path(os.environ.get("JAIC_STDLIB") or ROOT / "stdlib")
    return tuple(m for m in meta.UNUSED_MODULES if (stdlib / m).exists() or (stdlib / f"{m}.jai").exists())


def summary_markdown(a, session: Session, elapsed: float) -> str:
    hard = [m for m in session.mismatches if m.hard and not m.flaky]
    lines = ["### Metamorphic run", "",
             f"- sets: {' '.join(f'`{s}`' for s in a.sets)}; seed {a.seed}; transformations: {', '.join(a.chosen)}",
             f"- programs: {session.inputs}; variants compared: {sum(session.tried.values())}; "
             f"compiler runs: {session.runner.runs}; {elapsed:.0f} s",
             f"- mismatches: {len(hard)} confirmed, {len(session.mismatches) - len(hard)} soft or flaky"]
    lines += ["", "| transformation | variants | not applicable | mismatches |", "| --- | --- | --- | --- |"]
    for label in sorted(set(session.tried) | set(session.inapplicable)):
        n = sum(1 for m in hard if label_matches(m.label, label))
        lines.append(f"| {label} | {session.tried.get(label, 0)} | {session.inapplicable.get(label, 0)} | {n} |")
    if hard:
        lines += ["", "| case | transformations | kind | detail | saved |", "| --- | --- | --- | --- | --- |"]
        for m in hard:
            lines.append(f"| {m.case} | {m.label} | {m.kind} | {m.detail[:140].replace('|', '/')} | {m.saved} |")
    else:
        lines += ["", "No mismatches."]
    return "\n".join(lines) + "\n"


def label_matches(applied: str, label: str) -> bool:
    names = set(re.sub(r"\[.*?\]", "", applied).split("+"))
    return len(names) > 1 if label == "stack" else names == {label}


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    add_jaic_argument(ap, type=Path)
    ap.add_argument("sets", nargs="+")
    ap.add_argument("--seed", type=int, default=1, help="seed of every random choice (default 1)")
    ap.add_argument("--rounds", type=int, default=1, help="variants per transformation and program")
    ap.add_argument("--transforms", default="all", help=f"comma-separated subset of {','.join(meta.TRANSFORMS)} (default all)")
    ap.add_argument("--stack", type=int, default=3, help="also try this many transformations stacked in one variant (1: none)")
    ap.add_argument("--filter", default="", help="only programs whose id contains this")
    ap.add_argument("--jobs", "-j", type=int, default=3)
    ap.add_argument("--shard", type=shard, default=(1, 1), metavar="K/N")
    ap.add_argument("--time-budget", type=float, metavar="SECONDS", help="stop starting variants after this long")
    ap.add_argument("--out", type=Path, default=Path("target/metamorphic"), help="where reduced mismatches are saved")
    ap.add_argument("--no-reduce", action="store_true")
    ap.add_argument("--reduce-runs", type=int, default=300, help="compiler runs one reduction may use")
    ap.add_argument("--summary", help="write a Markdown summary here (a CI step summary)")
    ap.add_argument("--json", help="write every mismatch here")
    ap.add_argument("--timeout", type=float, default=TIMEOUT)
    ap.add_argument("--allow-stale", action="store_true", help="run even if jaic is older than the compiler sources")
    ap.add_argument("--build", metavar="FLAGS",
                    help="run programs as builds with these flags, not in the interpreter: "
                         "'-backend direct', '-backend direct -target wasm32-wasi'")
    a = ap.parse_args()
    a.chosen = list(meta.TRANSFORMS) if a.transforms == "all" else a.transforms.split(",")
    for name in a.chosen:
        if name not in meta.TRANSFORMS:
            ap.error(f"unknown transformation {name}")
    if not a.allow_stale and (stale := sweep.stale_sources(a.jaic)):
        sys.exit(f"jaic_meta: {a.jaic} is older than {stale}; rebuild it (or pass --allow-stale)")
    os.environ.setdefault("JAIC_STDLIB", str(ROOT / "stdlib"))
    a.out = a.out.resolve()
    work = Path(tempfile.mkdtemp(prefix="jaic_meta-work-"))
    inputs = [i for i in collect(a.sets, work, a.jaic, a.seed) if a.filter in i.id]
    inputs = take_shard(inputs, a.shard)
    if not inputs:
        ap.error("no programs selected")
    runner = Runner(a.jaic, a.timeout, a.build.split() if a.build else None)
    session = Session(a, runner, available_modules())
    started = time.monotonic()
    deadline = started + a.time_budget if a.time_budget else None

    def one(inp: Input):
        if deadline and time.monotonic() > deadline:
            return
        try:
            session.check_input(inp, deadline)
        except Exception as error:  # a tool bug on one program must not stop the run
            print(f"jaic_meta: {inp.id}: {error!r}", file=sys.stderr)
            if os.environ.get("JAIC_META_TRACE"):
                traceback.print_exc()
            session.count(session.tried, "tool error")
        done = session.inputs
        if done % 25 == 0:
            print(f"[{done}/{len(inputs)}] {len([m for m in session.mismatches if m.hard and not m.flaky])} mismatches "
                  f"({time.monotonic() - started:.0f} s)", file=sys.stderr, flush=True)

    with ThreadPoolExecutor(max_workers=max(1, a.jobs)) as pool:
        list(pool.map(one, inputs))
    elapsed = time.monotonic() - started
    for m in session.mismatches:
        marker = "MISMATCH" if m.hard and not m.flaky else ("flaky" if m.flaky else "soft")
        print(f"{marker} {m.case} [{m.label}] {m.kind}: {m.detail}" + (f"\n  saved: {m.saved}" if m.saved else ""))
    hard = [m for m in session.mismatches if m.hard and not m.flaky]
    counts = {}
    for m in hard:
        key = re.sub(r"\[.*?\]", "", m.label) if "+" not in m.label else "stack"
        counts[key] = counts.get(key, 0) + 1
    print(f"\n{session.inputs} programs, {sum(session.tried.values())} variants, {len(hard)} mismatches"
          + (f" ({', '.join(f'{k}: {v}' for k, v in sorted(counts.items()))})" if counts else "")
          + f"; {len(session.mismatches) - len(hard)} soft or flaky; {session.base_failed} programs skipped; {elapsed:.0f} s")
    if session.unstable:
        print(f"{len(session.unstable)} programs do not give one result twice and were not transformed: " + ", ".join(session.unstable))
    print("variants by transformation: " + ", ".join(f"{k} {v}" for k, v in sorted(session.tried.items())))
    print("not applicable: " + ", ".join(f"{k} {v}" for k, v in sorted(session.inapplicable.items())))
    if a.json:
        Path(a.json).write_text(json.dumps([vars(m) for m in session.mismatches], indent=1), encoding="utf-8")
    if a.summary:
        Path(a.summary).write_text(summary_markdown(a, session, elapsed), encoding="utf-8")
    shutil.rmtree(work, ignore_errors=True)
    return 1 if hard else 0


if __name__ == "__main__":
    sys.exit(main())
