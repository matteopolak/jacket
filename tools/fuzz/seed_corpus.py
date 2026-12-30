#!/usr/bin/env python3
"""Build the starting corpora under fuzz/corpus/<target>/ from the repository's own Jai files.

Nothing here is committed: the corpora are regenerated (and grown by fuzzing, cached in CI)
instead of storing megabytes in git. Minimize afterwards with `cargo fuzz cmin <target>`.

    python3 tools/fuzz/fuzz.py seed            # all targets
    python3 tools/fuzz/fuzz.py seed check lsp  # some targets
"""
import hashlib
import itertools
import json
import random

import sys
import zlib
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

FUZZ = ROOT / "fuzz"

# Programs: self-contained tests and examples (each has its own `main`; a tree may be a glob, as
# `stdlib/**/tests` names every module's tests), and fuzz/seeds: small
# hand-written edge cases (overflowing constants, recursive types, metaprogram misuse, ...) that
# found bugs or sit next to ones that did.
PROGRAMS = ["tests/compiler/regressions", "stdlib/**/tests", "tests/corpus/positive", "tests/corpus/negative", "tests/lint", "examples", "fuzz/seeds"]
# Source text only: modules are parsed, never compiled as a main file.
SOURCES = PROGRAMS + ["stdlib"]

# Seed trees by the group names fuzz/targets.json uses. The third-party corpus is read for the
# formatter only, since nobody formatted it with jaifmt (the repository's own files are formatted
# already). The target list, input sizes and seed limits live in that manifest; compiling targets
# get small files so libFuzzer's mutations stay fast, the lexer and parser take larger ones.
TREES = {"programs": PROGRAMS, "sources": SOURCES, "sources+upstream": SOURCES + ["corpus/upstream"]}


def load_targets():
    return json.loads((FUZZ / "targets.json").read_text(encoding="utf-8"))


def jai_files(trees, limit):
    for tree in trees:
        for directory in sorted(ROOT.glob(tree)):
            if not directory.is_dir():
                continue
            for path in sorted(directory.rglob("*.jai")):
                if path.is_file() and path.stat().st_size <= limit:
                    yield path


def lsp_session(text):
    """JSON-RPC lines (the lsp_json target's input) opening `text` and querying it."""
    uri = "file:///workspace/main.jai"
    lines = [
        {"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
            "uri": uri, "languageId": "jai", "version": 1, "text": text}}},
    ]
    rows = text.count("\n")
    for i, method in enumerate(["textDocument/hover", "textDocument/definition",
                                "textDocument/completion", "textDocument/documentSymbol",
                                "textDocument/semanticTokens/full"]):
        params = {"textDocument": {"uri": uri}}
        if "Symbol" not in method and "semantic" not in method:
            params["position"] = {"line": min(i * 3, rows), "character": 4}
        lines.append({"jsonrpc": "2.0", "id": i + 1, "method": method, "params": params})
    lines.append({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
        "textDocument": {"uri": uri, "version": 2},
        "contentChanges": [{"range": {"start": {"line": 0, "character": 0},
                                      "end": {"line": 0, "character": 0}}, "text": "x."}]}})
    lines.append({"jsonrpc": "2.0", "id": 9, "method": "shutdown"})
    lines.append({"jsonrpc": "2.0", "method": "exit"})
    return "\n".join(json.dumps(line) for line in lines).encode()


def session_seeds(out):
    """The `lsp_json` target's input: a session on each program that imports nothing, and the saved
    crash inputs, which are messages already. The target is for the messages: a program that brings
    in the library spends its time in the compiler, and is a seed of the other `lsp_` targets."""
    inputs = [lsp_session(text) for path in jai_files(PROGRAMS, 2048)
              if "#import" not in (text := path.read_bytes().decode("utf-8", "replace"))]
    inputs += [p.read_bytes() for p in sorted((FUZZ / "regressions" / "lsp_json").iterdir()) if p.is_file()]
    for data in inputs:
        (out / hashlib.sha1(data).hexdigest()).write_bytes(data)
    return len(inputs)


def config_seeds(out):
    """`jacket.toml` texts (the `jacket_config` target's input): the hand-written ones in
    fuzz/seeds_config plus each `jacket.toml` in the repository."""
    inputs = [p.read_bytes() for p in sorted((FUZZ / "seeds_config").glob("*.toml"))]
    for path in sorted(ROOT.rglob("jacket.toml")):
        if "target" in path.parts or "node_modules" in path.parts:
            continue
        inputs.append(path.read_bytes())
    for data in inputs:
        (out / hashlib.sha1(data).hexdigest()).write_bytes(data)
    return len(inputs)


def raw_seeds(target, out):
    """Seeds for a target whose input is not source text: the files in fuzz/seeds_raw/<target>."""
    inputs = [p.read_bytes() for p in sorted((FUZZ / "seeds_raw" / target).iterdir()) if p.is_file()]
    for data in inputs:
        (out / hashlib.sha1(data).hexdigest()).write_bytes(data)
    return len(inputs)


def workspace_seeds(out):
    """NUL-separated `main.jai`, `a.jai` and `b.jai` (the `lsp_workspace` target's input): the
    hand-written bundles in fuzz/seeds_workspace plus the loading pairs under tests/lsp and small single-file programs."""
    inputs = [p.read_bytes() for p in sorted((FUZZ / "seeds_workspace").glob("*.bundle"))]
    for main in sorted((ROOT / "tests" / "lsp").rglob("main.jai")):
        others = sorted(p for p in main.parent.glob("*.jai") if p != main)[:2]
        inputs.append(b"\0".join(p.read_bytes() for p in [main, *others]))
    # Single-file programs: most compile cleanly, which is what a rename needs.
    inputs += [p.read_bytes() for p in itertools.islice(jai_files(PROGRAMS, 3000), 400)]
    for data in inputs:
        (out / hashlib.sha1(data).hexdigest()).write_bytes(data)
    return len(inputs)


def dep_seeds(out):
    """The `jacket_dep` target's input: gitlinks, `.gitmodules`, `git ls-remote` output and a
    dependency's `jacket.toml`, separated by 0xff bytes. Each `jacket.toml` in the repository is
    the manifest of one seed; the git texts are one realistic project, some with paths that
    must be refused."""
    commit = "3f9c2a1" + "0" * 33
    staged = [
        f"160000 {commit} 0\tmodules/Lib\0100644 {'1' * 40} 0\tmain.jai\0",
        f"160000 {commit} 0\t../outside\0160000 {commit} 0\t/abs\0160000 {commit} 2\tmodules/Conflict\0",
        f"160000 {commit} 0\tmodules/a/./b\0160000 {commit} 0\tC:\\x\0",
    ]
    config = "submodule.Lib.path\nmodules/Lib\0submodule.Lib.url\nhttps://example.com/x/lib.git\0"
    remote = f"{commit}\trefs/tags/v1.2.0\n{'2' * 40}\trefs/tags/v1.2.0^{{}}\n{commit}\tHEAD\n{commit}\trefs/heads/main\n"
    manifests = [p.read_text(encoding="utf-8") for p in sorted(ROOT.rglob("jacket.toml"))
                 if "target" not in p.parts and "node_modules" not in p.parts]
    manifests += ["[package]\nmodule = \"modules/Lib\"\nimport-path = [\"vendor\"]\n[dependencies]\nother = { git = \"x/o\", version = \"^1\" }\n"]
    count = 0
    for i, manifest in enumerate(manifests):
        data = "\xff".join([staged[i % len(staged)], config, remote, manifest])
        data = data.encode("utf-8").replace("\xff".encode("utf-8"), b"\xff")
        (out / hashlib.sha1(data).hexdigest()).write_bytes(data)
        count += 1
    return count


def import_archive(members):
    """A `!<arch>` archive of `members` (name, bytes), padded as COFF archives are."""
    data = b"!<arch>\n"
    for name, body in members:
        data += f"{name:<16}{0:<12}{0:<6}{0:<6}{0:<8}{len(body):<10}`\n".encode()
        data += body + (b"\n" if len(body) % 2 else b"")
    return data


def short_import(machine, symbol, dll, flags):
    """A COFF short import object: `symbol` from `dll`, named as `flags` (bits 2-4) say."""
    names = symbol.encode() + b"\0" + dll.encode() + b"\0"
    header = (b"\0\0\xff\xff\0\0" + machine.to_bytes(2, "little") + b"\0" * 4
              + len(names).to_bytes(4, "little") + (7).to_bytes(2, "little") + flags.to_bytes(2, "little"))
    return header + names


def import_seeds(out):
    """The `windows_imports` target's input: a byte that picks the CPU, then an import library.
    Short import objects by ordinal and by each name rule, for each CPU, and an archive that
    mixes CPUs."""
    machines = [0x14C, 0x8664, 0xAA64, 0xA641]
    count = 0
    for pick, machine in enumerate(machines):
        members = [("/", b"\0" * 4), ("//", b"")]
        for rule in range(5):
            members.append(("k.dll/", short_import(machine, f"_Sym{rule}@8", "KERNEL32.dll", rule << 2)))
        members.append(("other.dll/", short_import(machines[(pick + 1) % 4], "Other", "other.dll", 1 << 2)))
        data = bytes([pick]) + import_archive(members)
        (out / hashlib.sha1(data).hexdigest()).write_bytes(data)
        count += 1
    return count


def diagnostic_seeds(out):
    """The `doc_diagnostic` target's input: findings as jailint and jaic print them (the
    tests/lint snapshots) and the cases the site's own colouring is checked against."""
    count = 0
    texts = [case["text"] for case in json.loads(
        (ROOT / "crates/jacket/src/doc/site/tests/fixtures/output.json").read_text(encoding="utf-8"))]
    for snap in sorted((ROOT / "tests" / "lint").rglob("*.snap"))[:400]:
        texts.append(snap.read_text(encoding="utf-8").split("---\n", 2)[-1])
    for text in texts:
        data = text.encode()
        (out / hashlib.sha1(data).hexdigest()).write_bytes(data)
        count += 1
    return count


def coverage_seeds(out):
    """The `coverage` target's input: a run file, a 0xff byte, and a line table, as
    `jaic -coverage` programs and `llvm-dwarfdump` write them."""
    table = (
        "0x00000010: DW_TAG_compile_unit\n  DW_AT_stmt_list (0x00000000)\n  DW_AT_comp_dir (\"/w\")\n"
        "debug_line[0x00000000]\nLine table prologue:\n    version: 4\n"
        "include_directories[  1] = \"src\"\n"
        "file_names[  1]:\n           name: \"a.jai\"\n      dir_index: 1\n"
        "file_names[  2]:\n           name: \"/abs/b.jai\"\n      dir_index: 0\n"
        "Address            Line   Column File   ISA Discriminator OpIndex Flags\n"
        "0x0000000000001000      3      1      1   0             0       0  is_stmt prologue_end\n"
        "0x0000000000001010      7      1      2   0             0       0  is_stmt\n"
        "0x0000000000001020      9      1      1   0             0       0  is_stmt\n"
        "0x0000000000001030      9      1      1   0             0       0  is_stmt end_sequence\n"
    )
    runs = [
        "jaic-coverage 2\nexe /w/tests\nmodule 3\n1000 1 7\n1010 0 0\n1020 0 1\ntest a\n0-1\ntest b\n2 0\n",
        "jaic-coverage 1\nexe /w/tests\nmodule 1\n1000 1 1\n",
        "jaic-coverage 2\ninterp\nfile /p/a.jai\n3 2\n4 0\ntest one\nfile /p/a.jai\n3-5 9\n",
    ]
    for run in runs:
        data = run.encode() + b"\xff" + table.encode()
        (out / hashlib.sha1(data).hexdigest()).write_bytes(data)
    return len(runs)


def codeview_seeds(out):
    """The `codeview` target's input: Jai type names as the compiler prints them for debug info."""
    names = [
        "s64", "[] s64", "[..] *Point", "[4] u8", "*void", "Table(string, s64, null, null, 70, true)",
        "Pair([] s64, (s64) -> bool)", "[] Table(s64, s64)::Entry", "#type (a: s64) -> bool",
        "Outer::Inner::Leaf", "Vector(3, float32)", "[16] [] [..] **u8", "Hash_Table(string, [4] Pair(u8, u8))",
    ]
    for name in names:
        data = name.encode()
        (out / hashlib.sha1(data).hexdigest()).write_bytes(data)
    return len(names)


def deb_seeds(out):
    """The `deb` target's input: Debian packages (`ar` archives), with odd-sized members before
    the data, and one cut short."""
    def member(name, body):
        header = f"{name:<16}{0:<12}{0:<6}{0:<6}{100644:<8}{len(body):<10}`\n".encode()
        return header + body + (b"\n" if len(body) % 2 else b"")

    packages = [
        b"!<arch>\n" + member("debian-binary", b"2.0\n") + member("control.tar.xz", b"abc") + member("data.tar.xz", b"payload"),
        b"!<arch>\n" + member("debian-binary/", b"2.0\n") + member("data.tar.zst/", b"z" * 33),
        b"!<arch>\n" + member("data.tar.gz", b"payload")[:-3],
    ]
    for data in packages:
        (out / hashlib.sha1(data).hexdigest()).write_bytes(data)
    return len(packages)


# Seed builders for targets whose input is not a Jai file, by their `seeds` name in fuzz/targets.json.
BUILDERS = {
    "dep": dep_seeds,
    "imports": import_seeds,
    "diagnostics": diagnostic_seeds,
    "coverage": coverage_seeds,
    "codeview": codeview_seeds,
    "deb": deb_seeds,
}


def trim_corpus(directory, limit):
    """Delete random files from `directory` until `limit` are left (no limit: keep all).

    libFuzzer's fork mode first runs the whole corpus in one process, outside `-max_total_time`,
    and `cargo fuzz cmin` runs it again. On the slow targets (a language-server session or a
    format-and-recompile per input, a few executions per second) the seed corpus alone took 13
    minutes each, so a nightly job passed its timeout. The seeds are added again every night and
    the sample differs each time, so the whole set is still covered over several nights.
    """
    if not limit or not directory.is_dir():
        return
    files = sorted(p for p in directory.iterdir() if p.is_file())
    if len(files) <= limit:
        return
    for path in random.sample(files, len(files) - limit):
        path.unlink()
    print(f"{directory.name}: kept {limit} of {len(files)} corpus files")


def shard_corpus(directory, shard):
    """Delete the files of `directory` that belong to another shard than `shard`, a pair (K, N).

    A file's name alone picks its shard, so the N shards together cover every input. Jobs that
    replay a corpus under AddressSanitizer split it this way: libFuzzer's fork mode replays all of it
    before its clock starts, at a few inputs a second.

    Example: `shard_corpus(FUZZ / "corpus" / "check", (2, 6))`.
    """
    index, count = shard
    files = [path for path in directory.iterdir() if path.is_file()]
    other = [path for path in files if zlib.crc32(path.name.encode()) % count != index - 1]
    for path in other:
        path.unlink()
    print(f"{directory.name}: shard {index}/{count} has {len(files) - len(other)} of {len(files)} corpus files")


def seed(targets):
    """Build the starting corpus of each named target (all when none are named)."""
    manifest = load_targets()
    for target in targets or list(manifest):
        if target not in manifest:
            raise SystemExit(f"unknown target {target}")
        if manifest[target]["seeds"] is None:
            continue
        out = FUZZ / "corpus" / target
        out.mkdir(parents=True, exist_ok=True)
        if manifest[target]["seeds"] == "raw":
            print(f"{target}: {raw_seeds(target, out)} seeds in {out.relative_to(ROOT)}")
            continue
        builder = {"configs": config_seeds, "sessions": session_seeds, "workspaces": workspace_seeds, **BUILDERS}.get(manifest[target]["seeds"])
        if builder:
            count = builder(out)
            print(f"{target}: {count} seeds in {out.relative_to(ROOT)}")
            continue
        trees, limit = TREES[manifest[target]["seeds"]], manifest[target]["seed_limit"]
        count = 0
        # Saved crash inputs are good starting points for finding their neighbours.
        regressions = sorted(p for p in (FUZZ / "regressions" / target).glob("*") if p.is_file())
        for path in [*jai_files(trees, limit), *regressions]:
            data = path.read_bytes()
            (out / hashlib.sha1(data).hexdigest()).write_bytes(data)
            count += 1
        print(f"{target}: {count} seeds in {out.relative_to(ROOT)}")
