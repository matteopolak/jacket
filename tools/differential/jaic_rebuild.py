#!/usr/bin/env python3
"""A build is reproducible, and a cached build after an edit equals a clean one.

Usage: tools/differential/jaic_rebuild.py [--jaic PATH] [--keep DIR] [--jobs N] SEED COUNT

For every seed, a program from tools/differential/jaigen_features.py and an edited copy of it are built with
`-threads 1` under each configuration:

- the edited program built twice without a cache must give byte-identical executables;
- building the original with `-cache` and then the edited program with the same cache must give the same
  executable, and the same output when run, as the clean build of the edited program.
"""

import argparse
import random
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.cli import add_jaic_argument

from differential import jaigen_features

CONFIGS = {
    "O0": ["-O0"],
    "O2": ["-O2"],
    "O2-module-units": ["-O2", "-module_units"],
    "direct": ["-backend", "direct"],
}

# A top-level declaration and its body, up to the closing brace in the first column.
DECL = re.compile(r"^(?:operator \S+|[A-Za-z_]\w*) ::[^\n]*\{\n(?:(?!\})[^\n]*\n)*\}\n", re.MULTILINE)


def edit(text, seed):
    """One random edit of the kind a person makes between two builds; the result still compiles."""
    r = random.Random(seed * 31 + 5)
    head = text.index('\n\n', text.index("#import")) + 2
    kinds = ["literal", "add_struct", "add_proc", "move_decl", "add_print", "rename"]
    for kind in r.sample(kinds, len(kinds)):
        if kind == "literal":
            found = list(re.finditer(r"print\(\"", text))
            if found:
                at = r.choice(found).end()
                return text[:at] + "~" + text[at:], kind
        if kind == "add_struct":
            return text[:head] + f"Added_{seed} :: struct {{ a: [{r.randint(1, 9)}] s64; }}\n" + text[head:], kind
        if kind == "add_proc":
            proc = f"added_{seed} :: () -> Type {{ return [{r.randint(1, 9)}] *u16; }}\n"
            main = text.index("main :: () {\n") + len("main :: () {\n")
            return text[:head] + proc + text[head:main] + f'    print("%\\n", added_{seed}());\n' + text[main:], kind
        if kind == "move_decl":
            found = [m for m in DECL.finditer(text) if not m.group().startswith(("main", "operator", "for_expansion"))]
            if found:
                m = r.choice(found)
                return text[:m.start()] + text[m.end():] + m.group(), kind
        if kind == "add_print":
            main = text.index("main :: () {\n") + len("main :: () {\n")
            return text[:main] + '    print("edited\\n");\n' + text[main:], kind
        if kind == "rename":
            found = re.findall(r"^run_(\w+) :: ", text, re.MULTILINE)
            if found:
                name = r.choice(found)
                return re.sub(rf"\brun_{name}\b", f"go_{name}", text), kind
    return text + "\n", "newline"


def run(cmd, cwd, timeout=300):
    try:
        p = subprocess.run([str(x) for x in cmd], cwd=cwd, capture_output=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return None, b"", b"timeout"
    return p.returncode, p.stdout, p.stderr


def check(jaic, seed, work):
    """The differences found for one seed, as lines."""
    d = work / f"rebuild-{seed}"
    shutil.rmtree(d, ignore_errors=True)
    d.mkdir(parents=True)
    main, exe = d / "main.jai", d / "out"
    before = jaigen_features.generate(seed)
    after, kind = edit(before, seed)
    bad = []

    def build(text, flags, cache=None):
        main.write_text(text, encoding="utf-8")
        exe.unlink(missing_ok=True)
        extra = ["-cache", cache] if cache else []
        code, out, err = run([jaic, main.name, "-exe", exe.name, "-threads", "1", *flags, *extra], d)
        if code != 0 or not exe.exists():
            return None, f"exit {code}: {err.decode(errors='replace')[:300]}"
        return exe.read_bytes(), None

    for name, flags in CONFIGS.items():
        clean, error = build(after, flags)
        if error:
            bad.append(f"{name}: clean build failed, {error}")
            continue
        behaviour = run([exe], d, 60)
        again, error = build(after, flags)
        if again != clean:
            bad.append(f"{name}: two clean builds differ ({error or 'bytes'})")
        cache = d / f"cache-{name}"
        _, error = build(before, flags, cache)
        if error:
            bad.append(f"{name}: build of the original with a cache failed, {error}")
            continue
        cached, error = build(after, flags, cache)
        if error:
            bad.append(f"{name}: cached build failed after `{kind}`, {error}")
            continue
        if run([exe], d, 60)[:2] != behaviour[:2]:
            bad.append(f"{name}: cached build after `{kind}` behaves differently")
        elif cached != clean:
            bad.append(f"{name}: cached build after `{kind}` has different bytes")
    if not bad:
        shutil.rmtree(d, ignore_errors=True)
    return [f"seed {seed} {line}" for line in bad]


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    add_jaic_argument(ap, type=str)
    ap.add_argument("seed", type=int)
    ap.add_argument("count", type=int)
    ap.add_argument("--keep", help="directory to work in; failing seeds stay there (default: a temp dir)")
    ap.add_argument("--jobs", "-j", type=int, default=4)
    a = ap.parse_args()
    jaic = Path(a.jaic).resolve()
    work = Path(a.keep).resolve() if a.keep else Path(tempfile.mkdtemp(prefix="jaic_rebuild-"))
    work.mkdir(parents=True, exist_ok=True)
    failed = 0
    with ThreadPoolExecutor(max_workers=max(1, a.jobs)) as pool:
        for lines in pool.map(lambda s: check(jaic, s, work), range(a.seed, a.seed + a.count)):
            failed += bool(lines)
            for line in lines:
                print(line, flush=True)
    print(f"{a.count} seeds, {failed} with differences")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
