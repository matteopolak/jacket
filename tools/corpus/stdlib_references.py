#!/usr/bin/env python3
"""Check public Jai projects with `jaic -check -emit_references` and collect the standard library
declarations their own files use.

The projects are third-party and unreviewed: every `jaic` run goes through `bench.sandbox.Sandbox`
(no network, writes only to the run's scratch folder, reads limited to the system, the `jaic` build,
the stdlib and the project), as the upstream sweep does ([upstream corpus](../../docs/maintainers/tools/upstream-corpus.md#sandbox)).
A platform without a sandbox refuses unless `--no-sandbox` is passed.

    python3 tools/corpus/stdlib_references.py --jaic target/release/jaic --out refs
    python3 tools/corpus/stdlib_references.py --jaic target/release/jaic --out refs --filter focus --jobs 2

What is checked, per project (a directory under `corpus/upstream` or `<sources>/repos/github`):
  - every case of `corpus/upstreams.json` for it, with its `args` (disabled and review-pending
    cases too: nothing is run, the code is only type-checked);
  - for a project with no case, up to `--per-repo` entry points: files that declare `main`, then
    `build.jai`, `first.jai` and `module.jai`, the shallowest first.
A project that fails to check contributes nothing; `units.jsonl` records why, and the token audit
covers it.

Outputs in `--out`:
  units.jsonl       one row per checked entry: repo, entry, status (ok, failed, timeout), seconds, error.
  references.jsonl  one row per use: repo, url, commit, file (relative to the repo), line, column, and
                    the declaration (module, name, kind, declared file and line) and, for a call, the parameters it
                    passed an argument for (`passed`). A use in a
                    dependency linked into a project counts for the dependency's own repo.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from corpus import upstream_manifest, upstream_sandbox as usb
from toolkit.repo import ROOT

MAIN = re.compile(r"^[ \t]*main[ \t]*::", re.M)
SKIPPED_DIRECTORIES = {".git", "node_modules", ".build"}
# After files that declare `main`: the names a project's own build or library starts from.
FALLBACK_ENTRIES = ("build.jai", "first.jai", "module.jai")


@dataclass
class Repo:
    id: str
    path: Path
    url: str
    commit: str | None
    fork: bool
    source: str
    checkable: bool = True


@dataclass
class Unit:
    repo: str
    entry: Path
    args: list[str]


def load_jsonl(path: Path) -> list[dict]:
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def mirror_head(git_dir: Path) -> str | None:
    """HEAD of the bare mirror a clone was exported from, or None when there is no mirror."""
    if not git_dir.is_dir():
        return None
    run = subprocess.run(["git", "--git-dir", str(git_dir), "rev-parse", "HEAD"], capture_output=True, text=True, encoding="utf-8")
    return run.stdout.strip() or None


def text_only_repos(sources: Path) -> set[str]:
    """Directory names (lowercase) of the repositories marked `text-only` in `inventory/high-risk-review.tsv`
    (columns: repo, decision, reason). The audit reads them as text; they are never checked."""
    review = sources / "inventory/high-risk-review.tsv"
    if not review.exists():
        return set()
    rows = (line.split("\t") for line in review.read_text(encoding="utf-8").splitlines() if line.strip() and not line.startswith("#"))
    return {row[0].replace("/", "--").lower() for row in rows if len(row) > 1 and row[1] == "text-only"}


def discover_repos(root: Path, sources: Path, corpus: Path) -> list[Repo]:
    """The pinned corpus and the cloned reference repositories, with the URL and commit each was taken at."""
    pins = {p["repository"].replace("/", "--"): p for p in json.loads((root / "corpus/upstreams.json").read_text(encoding="utf-8"))["projects"]}
    inventory = {r["full_name"].replace("/", "--").lower(): r for r in load_jsonl(sources / "inventory/inventory-repos.jsonl")}
    references = {Path(r["path"]).name: r for r in load_jsonl(sources / "inventory/reference-repos.jsonl")}
    repos: list[Repo] = []
    text_only = text_only_repos(sources)
    taken: set[str] = set()
    if corpus.is_dir():
        for path in sorted(corpus.iterdir()):
            if not path.is_dir() or path.name.startswith("_"):
                continue
            pin = pins.get(path.name)
            info = inventory.get(path.name.lower())
            url = f"https://github.com/{pin['repository']}" if pin else (info["url"] if info else "https://github.com/" + path.name.replace("--", "/", 1))
            repos.append(Repo("corpus/" + path.name, path, url, pin["revision"] if pin else None, bool(info and info["fork"]), "corpus/upstream"))
            taken.add(path.name)
    github = sources / "repos/github"
    if github.is_dir():
        for path in sorted(github.iterdir()):
            if not path.is_dir() or path.name in taken:
                continue
            info = inventory.get(path.name.lower())
            ref = references.get(path.name)
            url = ref["url"] if ref else (info["url"] if info else "https://github.com/" + path.name.replace("--", "/", 1))
            commit = ref["commit"] if ref else mirror_head(sources / "output/cache/upstream" / (path.name + ".git"))
            repos.append(Repo("github/" + path.name, path, url, commit, bool(info and info["fork"]), "repos/github", path.name.lower() not in text_only))
    return repos


def entry_points(repo: Path, limit: int) -> list[Path]:
    """Up to `limit` files to check a project from: those declaring `main`, then the usual build and
    library roots, the shallowest first."""
    mains: list[Path] = []
    fallbacks: list[Path] = []
    for directory, names, files in os.walk(repo):
        names[:] = sorted(n for n in names if n not in SKIPPED_DIRECTORIES)
        for name in sorted(files):
            if not name.endswith(".jai"):
                continue
            path = Path(directory) / name
            try:
                text = path.read_text(errors="replace", encoding="utf-8")
            except OSError:
                continue
            if MAIN.search(text):
                mains.append(path)
            elif name in FALLBACK_ENTRIES:
                fallbacks.append(path)

    def depth(path: Path):
        return (len(path.relative_to(repo).parts), str(path))

    return (sorted(mains, key=depth) + sorted(fallbacks, key=depth))[:limit]


def plan(repos: list[Repo], cases: list[dict], corpus: Path, per_repo: int, text: str) -> list[Unit]:
    """The entries to check: every case, then entry points for the projects no case names."""
    by_dir = {r.path.name: r for r in repos if r.source == "corpus/upstream"}
    units: list[Unit] = []
    covered: set[str] = set()
    for case in cases:
        owner = case["path"].split("/")[0]
        repo = by_dir.get(owner)
        if repo is None or text not in case["id"]:
            continue
        covered.add(repo.id)
        units.append(Unit(repo.id, corpus / case["path"], list(case.get("args", []))))
    for repo in repos:
        if repo.checkable and repo.id not in covered and text in repo.id:
            units.extend(Unit(repo.id, entry, []) for entry in entry_points(repo.path, per_repo))
    return units


def import_arguments(repo: Path, entry: Path) -> list[str]:
    """`-I` folders for a project's own modules: its root and its `modules` folder."""
    folders = [repo, repo / "modules", entry.parent / "modules"]
    return [a for f in dict.fromkeys(folders) if f.is_dir() for a in ("-I", str(f))]


def check(unit: Unit, repo: Repo, jaic: str, stdlib: Path, reads: list[Path], sandboxed: bool, timeout: float) -> tuple[dict, list[dict]]:
    """Run one check; returns its `units.jsonl` row and the references it wrote (raw)."""
    scratch = usb.scratch_dir("refs")
    out = scratch / "refs.jsonl"
    started = time.monotonic()
    row = {"repo": unit.repo, "entry": str(unit.entry.relative_to(repo.path)) if unit.entry.is_relative_to(repo.path) else str(unit.entry)}
    command = [jaic, str(unit.entry), "-check", "-quiet", "-emit_references", str(out), *import_arguments(repo.path, unit.entry), *unit.args]
    env = {**os.environ, "JAIC_STDLIB": str(stdlib)}
    box = None
    if sandboxed:
        box = usb.make_sandbox([*reads, repo.path, scratch], [scratch])
        command, env = usb.confine(box, scratch, command, env)
    try:
        run = subprocess.run(command, cwd=unit.entry.parent, env=env, capture_output=True, text=True, timeout=timeout, stdin=subprocess.DEVNULL, encoding="utf-8")
        row["status"] = "ok" if run.returncode == 0 and out.exists() else "failed"
        if row["status"] == "failed":
            lines = [line for line in (run.stderr or run.stdout).splitlines() if line.strip()]
            row["error"] = lines[0][:300] if lines else f"exit {run.returncode}"
    except subprocess.TimeoutExpired:
        row["status"] = "timeout"
    if box:
        box.close()
    row["seconds"] = round(time.monotonic() - started, 2)
    found = load_jsonl(out) if row["status"] == "ok" else []
    row["references"] = len(found)
    shutil.rmtree(scratch, ignore_errors=True)
    return row, found


def attribute(found: list[dict], roots: list[tuple[str, Repo]]) -> list[dict]:
    """Rows for `references.jsonl`: each use goes to the repository its file lies in (a dependency
    linked into the project is its own repository); a use outside every repository is dropped."""
    rows = []
    for ref in found:
        used = os.path.realpath(ref["used"]["file"])
        for prefix, repo in roots:
            if used.startswith(prefix):
                rows.append({
                    "repo": repo.id, "url": repo.url, "commit": repo.commit,
                    "file": Path(used[len(prefix):]).as_posix(), "line": ref["used"]["line"], "column": ref["used"]["column"],
                    "module": ref["module"], "name": ref["name"], "kind": ref["kind"],
                    "declared_file": ref["declared"]["file"], "declared_line": ref["declared"]["line"],
                    **({"passed": ref["passed"]} if "passed" in ref else {}),
                })
                break
    return rows


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--jaic", required=True, help="the jaic binary (needs -emit_references)")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--stdlib", type=Path, default=ROOT / "stdlib")
    ap.add_argument("--sources", type=Path, default=os.environ.get("JACKET_SOURCES"), required="JACKET_SOURCES" not in os.environ,
                    help="the folder holding repos/github and inventory (default: $JACKET_SOURCES)")
    ap.add_argument("--corpus", type=Path, default=None, help="corpus/upstream (default: the main checkout's)")
    ap.add_argument("--cases", type=Path, default=ROOT / "corpus/upstreams.json")
    ap.add_argument("--filter", default="", help="only repositories and cases whose id contains this")
    ap.add_argument("--per-repo", type=int, default=3, help="entry points per repository that has no case")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--timeout", type=float, default=180.0, help="seconds per check")
    ap.add_argument("--no-sandbox", action="store_true", help="run unconfined (otherwise refused where no sandbox exists)")
    args = ap.parse_args()
    corpus = args.corpus or next(p for p in (ROOT / "corpus/upstream", *[a / "corpus/upstream" for a in ROOT.parents]) if p.is_dir())
    corpus = corpus.resolve()
    sandboxed = usb.policy(args.no_sandbox)
    jaic = str(Path(args.jaic).resolve())  # each check runs in the folder of its entry file
    stdlib = args.stdlib.resolve()
    reads = usb.jaic_reads(jaic, stdlib, corpus) + [Path(tempfile.gettempdir())]
    repos = discover_repos(ROOT, args.sources, corpus)
    by_id = {r.id: r for r in repos}
    units = plan(repos, upstream_manifest.cases(args.cases), corpus, args.per_repo, args.filter)
    roots = sorted(((os.path.realpath(r.path) + os.sep, r) for r in repos), key=lambda x: -len(x[0]))
    args.out.mkdir(parents=True, exist_ok=True)
    print(f"{len(units)} entries in {len({u.repo for u in units})} repositories", file=sys.stderr)
    seen: set[tuple] = set()
    totals = {"ok": 0, "failed": 0, "timeout": 0}
    with open(args.out / "units.jsonl", "w", encoding="utf-8") as unit_file, open(args.out / "references.jsonl", "w", encoding="utf-8") as ref_file:
        with ThreadPoolExecutor(args.jobs) as pool:
            futures = [pool.submit(check, u, by_id[u.repo], jaic, stdlib, reads, sandboxed, args.timeout) for u in units]
            for n, future in enumerate(as_completed(futures), 1):
                row, found = future.result()
                totals[row["status"]] += 1
                unit_file.write(json.dumps(row) + "\n")
                for ref in attribute(found, roots):
                    key = (ref["repo"], ref["file"], ref["line"], ref["column"], ref["module"], ref["name"])
                    if key not in seen:
                        seen.add(key)
                        ref_file.write(json.dumps(ref) + "\n")
                if n % 50 == 0:
                    print(f"checked {n}/{len(units)}: {totals}", file=sys.stderr)
    rows = load_jsonl(args.out / "units.jsonl")
    repos_ok = {row["repo"] for row in rows if row["status"] == "ok"}
    print(f"{totals}; {len(repos_ok)} repositories checked", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
