#!/usr/bin/env python3
"""The text audit: which public Jai projects use each hand-written stdlib API.

Reads (as text only, never compiles) the pinned clones in corpus/upstream and the
clones under <sources>/repos/github, and writes one row per public stdlib API with
the repositories that use it. tools/sources/catalogue.py merges these rows with the
compiler-resolved uses of tools/corpus/stdlib_references.py.

    JACKET_SOURCES=<sources folder> python3 -I tools/sources/text_audit.py \\
        --jacket target/debug/jacket --out audit            # first run: lists the APIs with `jacket doc`
    JACKET_SOURCES=<sources folder> python3 -I tools/sources/text_audit.py --out audit
                                                            # later runs re-use audit/apis.json
    ... --refresh-apis --jacket <jacket> --jobs 8           # list the APIs again

Outputs (in --out): stdlib-corpus.jsonl, summary.md, apis.json (the API manifest).

How it works
  1. API manifest: `jacket doc --check --emit-input` writes the resolved view model of
     every stdlib module (jaic's own declaration index); public, non-private top-level
     items become rows. Modules under Extensions/ and generated bindings (listed in
     generated_modules.json) are not audited, but their names still count as
     possible providers when deciding whether a use is ambiguous.
  2. Each repo's .jai files are tokenised (comments, strings and #string text skipped).
     Per file: #import / #load directives, names declared (`n ::`, `n :=`, `n :`), and uses
     of any stdlib API name (not a member access, not a declaration, not a named argument).
  3. Files joined by #load share a scope ("component"). A use of name n is cited when exactly
     one imported stdlib module provides n and n is not declared in anything the component
     can see (its own files, local modules it imports, or same-named modules found in other
     repos). It is ambiguous when n is declared there or several imported modules provide it.
     `alias.n` where alias :: #import "M" is cited for M outright.
  4. A repo is vendored (excluded) when it holds three or more directories named like a
     stdlib module with a module.jai, or Basic/module.jai, or Preload.jai. A repo with fewer
     keeps its other citations, but a directory named like module M makes imports of M
     in that repo not count (the repo's own M shadows it).
"""

import argparse
import html
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from collections import defaultdict
from multiprocessing import Pool

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

# ---------------------------------------------------------------- API manifest

TAG = re.compile(r"<[^>]+>")


def plain(s):
    return html.unescape(TAG.sub("", s or "")).strip()


def generated_modules(root):
    """Modules whose declarations come from a bindings generator (not audited; their names still count
    as providers), from generated_modules.json next to this file."""
    with open(
        os.path.join(
            os.path.dirname(os.path.abspath(__file__)), "generated_modules.json"
        ), encoding="utf-8"
    ) as f:
        return set(json.load(f))


# Files holding declarations a generator writes inside an otherwise hand-written module.
GENERATED_FILES = {"Socket": "internal/net/socket-abi-*.jai"}
DECL = re.compile(r"^[ \t]*([A-Za-z_]\w*)[ \t]*(?:::|:=|:)", re.M)


def generated_names(root):
    import glob

    out = {}
    for mod, pat in GENERATED_FILES.items():
        names = set()
        for p in glob.glob(os.path.join(root, "stdlib", pat)):
            names |= set(DECL.findall(open(p, errors="replace", encoding="utf-8").read()))
        out[mod] = names
    return out


def build_apis(root, jacket, work):
    stdlib = os.path.join(root, "stdlib")
    tmp = os.path.join(work, "doc")
    shutil.rmtree(tmp, ignore_errors=True)
    os.makedirs(tmp)
    # Copy without tests so the repo's jacket.toml is not applied.
    subprocess.run(
        ["rsync", "-a", "--exclude", "tests", stdlib + "/", tmp + "/stdlib/"],
        check=True,
    )
    env = dict(os.environ, JAIC_STDLIB=tmp + "/stdlib")
    vm = os.path.join(tmp, "vm")
    # The command ends with a theme-cache error when the cache is not writable; the view model
    # is written before that, so only its absence is a failure.
    subprocess.run(
        [jacket, "doc", "--check", "--emit-input", vm, "stdlib"],
        cwd=tmp,
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    mdir = os.path.join(vm, "modules")
    if not os.path.isdir(mdir):
        sys.exit("jacket doc wrote no view model; pass a working --jacket binary")
    gen = generated_modules(root)
    gen_names = generated_names(root)
    apis, seen = [], set()
    for fn in sorted(os.listdir(mdir)):
        d = json.load(open(os.path.join(mdir, fn), encoding="utf-8"))
        mod = d["id"]
        generated = mod in gen
        extension = mod.startswith("Extensions/") or mod == "Extensions"
        for it in d["items"]:
            c = it["content"]
            t = c["title"]
            name = t["label"]
            key = (mod, name)
            if key in seen:
                continue
            seen.add(key)
            if c.get("private"):
                continue
            if c["overloads"]:
                sig = plain(c["overloads"][0]["signature_html"])
                if len(c["overloads"]) > 1:
                    sig += "  (+%d overloads)" % (len(c["overloads"]) - 1)
            elif c.get("value_html"):
                sig = "%s :: %s" % (name, plain(c["value_html"]))
            else:
                sig = plain(c.get("declaration_html", "")).split("\n")[0]
            apis.append(
                {
                    "module": mod,
                    "name": name,
                    "kind": t["kind"],
                    "signature": sig[:300],
                    "foreign": bool(t["foreign"]),
                    "generated_module": generated,
                    "extension": extension,
                    "generated_name": name in gen_names.get(mod, ()),
                }
            )
    return apis


# ------------------------------------------------------------------ tokenising

RX = re.compile(
    r"""
  (?P<lc>//[^\n]*)
 |(?P<bc>/\*)
 |(?P<str>"(?:\\.|[^"\\\n])*")
 |(?P<here>\#string[ \t]+[A-Za-z_]\w*)
 |(?P<dir>\#[A-Za-z_]\w*(?:,[A-Za-z_]\w*)*)
 |(?P<id>[A-Za-z_]\w*)
 |(?P<op>::|:=|\.\.\.?|[=!<>+\-*/|&%^~]=|[:.(=,$])
""",
    re.X,
)


def tokenize(text):
    toks = []
    pos, n = 0, len(text)
    search = RX.search
    while pos < n:
        m = search(text, pos)
        if not m:
            break
        k = m.lastgroup
        pos = m.end()
        if k == "id":
            toks.append(("i", m.group(), m.start()))
        elif k == "op":
            toks.append(("p", m.group(), m.start()))
        elif k == "str":
            toks.append(("s", m.group()[1:-1], m.start()))
        elif k == "dir":
            toks.append(("d", m.group(), m.start()))
        elif k == "bc":
            depth = 1
            while depth and pos < n:
                a = text.find("/*", pos)
                b = text.find("*/", pos)
                if b < 0:
                    pos = n
                    break
                if 0 <= a < b:
                    depth += 1
                    pos = a + 2
                else:
                    depth -= 1
                    pos = b + 2
        elif k == "here":
            delim = m.group().split()[1]
            e = re.compile(r"^[ \t]*" + re.escape(delim) + r"\b", re.M).search(
                text, pos
            )
            pos = e.end() if e else n
    return toks


API_NAMES = frozenset()


def init_worker(names):
    global API_NAMES
    API_NAMES = names


def parse_file(path):
    try:
        with open(path, "rb") as f:
            text = f.read().decode("utf-8", "replace")
    except OSError:
        return None
    toks = tokenize(text)
    imports, loads = [], []
    tops, vars_ = set(), set()
    uses = {}
    nt = len(toks)
    for i, (k, v, pos) in enumerate(toks):
        if k == "d":
            if v.startswith("#import") or v.startswith("#load"):
                if i + 1 < nt and toks[i + 1][0] == "s":
                    s = toks[i + 1][1]
                    if v.startswith("#load"):
                        loads.append(s)
                    else:
                        alias = None
                        using = i >= 1 and toks[i - 1][1] == "using"
                        if i >= 2 and toks[i - 1][1] == "::" and toks[i - 2][0] == "i":
                            alias = toks[i - 2][1]
                            using = i >= 3 and toks[i - 3][1] == "using"
                        opts = v.split(",")[1:]
                        imports.append((alias, s, opts[0] if opts else "", using))
            continue
        if k != "i" or v not in API_NAMES:
            continue
        prev = toks[i - 1][1] if i else ""
        prevk = toks[i - 1][0] if i else ""
        nxt = toks[i + 1][1] if i + 1 < nt else ""
        nxtk = toks[i + 1][0] if i + 1 < nt else ""
        if nxtk == "p" and nxt in ("::", ":=", ":"):
            (tops if nxt == "::" else vars_).add(v)
            continue
        if prevk == "p" and prev == "$":
            vars_.add(v)
            continue
        qual = None
        if prevk == "p" and prev == ".":
            if i >= 2 and toks[i - 2][0] == "i":
                qual = toks[i - 2][1]
            else:
                continue
        elif nxtk == "p" and nxt == "=" and prev in ("(", ","):
            continue
        key = (v, qual, nxt == "(")
        e = uses.get(key)
        if e is None:
            uses[key] = [1, [text.count("\n", 0, pos) + 1]]
        else:
            e[0] += 1
            if len(e[1]) < 3:
                e[1].append(text.count("\n", 0, pos) + 1)
    return {
        "imports": imports,
        "loads": loads,
        "tops": tops,
        "vars": vars_,
        "uses": uses,
    }


def scan_repo(args):
    rid, root = args
    files, mod_dirs, has_preload = {}, [], False
    for dp, dns, fns in os.walk(root):
        dns[:] = [d for d in dns if d not in (".git", "node_modules", ".build")]
        rel_dir = os.path.relpath(dp, root)
        rel_dir = "" if rel_dir == "." else rel_dir
        for fn in fns:
            if not fn.endswith(".jai"):
                continue
            rel = os.path.join(rel_dir, fn)
            if fn == "module.jai":
                mod_dirs.append(rel_dir)
            if fn == "Preload.jai":
                has_preload = True
            full = os.path.join(root, rel)
            if not os.path.isfile(full):
                continue
            r = parse_file(full)
            if r is not None:
                files[rel] = r
    return rid, {"files": files, "mod_dirs": mod_dirs, "has_preload": has_preload}


# ------------------------------------------------------------------- resolving


class DSU:
    def __init__(self):
        self.p = {}

    def find(self, x):
        self.p.setdefault(x, x)
        while self.p[x] != x:
            self.p[x] = self.p[self.p[x]]
            x = self.p[x]
        return x

    def union(self, a, b):
        self.p[self.find(a)] = self.find(b)


def mirror_head(git_dir):
    """HEAD of the bare mirror a clone was exported from (None if there is no mirror)."""
    if not os.path.isdir(git_dir):
        return None
    r = subprocess.run(
        ["git", "--git-dir", git_dir, "rev-parse", "HEAD"],
        capture_output=True,
        text=True, encoding="utf-8",
    )
    return r.stdout.strip() or None


def discover_repos(root, sources):
    repos = []
    up = json.load(open(os.path.join(root, "corpus/upstreams.json"), encoding="utf-8"))["projects"]
    rev = {p["repository"].replace("/", "--"): p for p in up}
    udir = os.path.join(root, "corpus/upstream")
    inv = {}
    ipath = os.path.join(sources, "inventory/inventory-repos.jsonl")
    if os.path.exists(ipath):
        for line in open(ipath, encoding="utf-8"):
            r = json.loads(line)
            inv[r["full_name"].replace("/", "--").lower()] = r
    if os.path.isdir(udir):
        for d in sorted(os.listdir(udir)):
            p = os.path.join(udir, d)
            if not os.path.isdir(p):
                continue
            meta = rev.get(d)
            url = "https://github.com/" + meta["repository"] if meta else None
            i = inv.get(d.lower())
            if url is None and i:
                url = i["url"]
            repos.append(
                {
                    "id": "corpus/" + d,
                    "path": p,
                    "url": url or "https://github.com/" + d.replace("--", "/", 1),
                    "commit": meta["revision"] if meta else None,
                    "fork": bool(i and i["fork"]),
                    "source": "corpus/upstream",
                }
            )
    gdir = os.path.join(sources, "repos/github")
    refs = {}
    rpath = os.path.join(sources, "inventory/reference-repos.jsonl")
    if os.path.exists(rpath):
        for line in open(rpath, encoding="utf-8"):
            x = json.loads(line)
            refs[os.path.basename(x["path"])] = x
    have = {r["id"].split("/", 1)[1] for r in repos}
    mirrors = os.path.join(sources, "output/cache/upstream")
    if os.path.isdir(gdir):
        for d in sorted(os.listdir(gdir)):
            p = os.path.join(gdir, d)
            if not os.path.isdir(p) or d in have:
                continue
            i = inv.get(d.lower())
            ref = refs.get(d)
            url = (
                ref["url"]
                if ref
                else (
                    i["url"] if i else "https://github.com/" + d.replace("--", "/", 1)
                )
            )
            commit = (
                ref["commit"] if ref else mirror_head(os.path.join(mirrors, d + ".git"))
            )
            repos.append(
                {
                    "id": "github/" + d,
                    "path": p,
                    "url": url,
                    "commit": commit,
                    "fork": bool(i and i["fork"]),
                    "source": "repos/github",
                }
            )
    return repos


def norm(p):
    return os.path.normpath(p)


def resolve(apis, repos, results, args):
    by_mod = defaultdict(set)  # module -> names
    providers = defaultdict(set)  # name -> modules
    kinds = {}
    for a in apis:
        by_mod[a["module"]].add(a["name"])
        providers[a["name"]].add(a["module"])
        kinds[(a["module"], a["name"])] = a
    stdlib_mods = set(by_mod)
    top_names = {m for m in stdlib_mods if "/" not in m}
    PRELUDE = "prelude"

    # External module index: names (from the API set) declared by same-named dirs/files anywhere.
    ext_defs = defaultdict(set)
    for rid, res in results.items():
        files = res["files"]
        for d in res["mod_dirs"]:
            nm = os.path.basename(d) if d else None
            if not nm or nm in stdlib_mods:
                continue
            pre = d + os.sep
            for rel, f in files.items():
                if rel.startswith(pre):
                    ext_defs[nm] |= f["tops"]
        for rel, f in files.items():
            base = os.path.basename(rel)[:-4]
            if base != "module" and base not in stdlib_mods:
                ext_defs[base] |= f["tops"]

    acc = {}  # (module,name) -> dict
    vendored_repos = {}
    repo_stats = {}
    raw = defaultdict(lambda: [0, set()])  # name -> uses, repos

    for r in repos:
        rid = r["id"]
        res = results.get(rid)
        if res is None:
            continue
        files = res["files"]
        names = {os.path.basename(d) for d in res["mod_dirs"] if d}
        vend_names = names & top_names
        is_vendored = len(vend_names) >= 3 or "Basic" in names or res["has_preload"]
        r["jai_files"] = len(files)
        if is_vendored:
            vendored_repos[rid] = {
                "url": r["url"],
                "modules": sorted(vend_names),
                "preload": res["has_preload"],
            }
            continue
        vend_dirs = [
            d for d in res["mod_dirs"] if d and os.path.basename(d) in vend_names
        ]
        vend_prefix = tuple(d + os.sep for d in vend_dirs)
        live = {
            rel: f
            for rel, f in files.items()
            if not (vend_prefix and rel.startswith(vend_prefix))
        }
        # components
        dsu = DSU()
        for rel, f in live.items():
            dsu.find(rel)
            for ld in f["loads"]:
                tgt = norm(os.path.join(os.path.dirname(rel), ld))
                if tgt in live:
                    dsu.union(rel, tgt)
        comp_files = defaultdict(list)
        for rel in live:
            comp_files[dsu.find(rel)].append(rel)
        # local modules: name -> component roots
        local_mod = defaultdict(set)
        for d in res["mod_dirs"]:
            if d:
                local_mod[os.path.basename(d)].add(
                    dsu.find(os.path.join(d, "module.jai"))
                    if os.path.join(d, "module.jai") in live
                    else None
                )
        for rel in live:
            b = os.path.basename(rel)[:-4]
            if b != "module":
                local_mod[b].add(dsu.find(rel))
        for k in local_mod:
            local_mod[k].discard(None)
        comp_tops = {
            c: set().union(*(live[x]["tops"] for x in fl))
            for c, fl in comp_files.items()
        }
        comp_info = {}
        for c, fl in comp_files.items():
            imps = []  # stdlib module imports
            aliases = {}
            vis = set(comp_tops[c])
            for x in fl:
                for alias, s, opt, using in live[x]["imports"]:
                    if opt in ("file", "dir"):
                        tgt = norm(os.path.join(os.path.dirname(x), s))
                        for cand in (
                            tgt,
                            tgt + ".jai",
                            os.path.join(tgt, "module.jai"),
                        ):
                            if cand in live:
                                vis |= comp_tops[dsu.find(cand)]
                                break
                        continue
                    if opt:
                        continue
                    if s in stdlib_mods and os.path.basename(s) not in vend_names:
                        imps.append(s)
                        if alias:
                            aliases[alias] = s
                        aliases.setdefault(os.path.basename(s), s)
                    else:
                        for lc in local_mod.get(s, ()):
                            vis |= comp_tops[lc]
                            # stdlib modules a local module re-exports with `using`
                            for y in comp_files[lc]:
                                for _a, s2, o2, u2 in live[y]["imports"]:
                                    if (
                                        u2
                                        and not o2
                                        and s2 in stdlib_mods
                                        and os.path.basename(s2) not in vend_names
                                    ):
                                        imps.append(s2)
                        vis |= ext_defs.get(s, set())
            comp_info[c] = (set(imps), aliases, vis)

        for rel, f in live.items():
            c = dsu.find(rel)
            imps, aliases, vis = comp_info[c]
            for (name, qual, call), (cnt, lines) in f["uses"].items():
                if qual is None:
                    e = raw[name]
                    e[0] += cnt
                    e[1].add(rid)
                if qual is not None:
                    m = aliases.get(qual)
                    if m is None or name not in by_mod[m]:
                        continue
                    cands, status = [m], "cited"
                else:
                    prov = {m for m in providers[name] if m in imps}
                    if PRELUDE in providers[name]:
                        prov.add(PRELUDE)
                    if not prov:
                        continue
                    if name in vis or (not call and name in f["vars"]):
                        cands, status = sorted(prov), "ambiguous"
                    elif len(prov) == 1:
                        cands, status = sorted(prov), "cited"
                    else:
                        cands, status = sorted(prov), "ambiguous"
                for m in cands:
                    e = acc.setdefault(
                        (m, name),
                        {
                            "repos": set(),
                            "uses": 0,
                            "cites": [],
                            "amb_repos": set(),
                            "amb_uses": 0,
                        },
                    )
                    if status == "cited":
                        e["repos"].add(rid)
                        e["uses"] += cnt
                        if len(e["cites"]) < 60:
                            e["cites"].append(
                                (rid, rel, lines[0], qual is not None or call)
                            )
                    else:
                        e["amb_repos"].add(rid)
                        e["amb_uses"] += cnt
        repo_stats[rid] = len(live)
    return acc, raw, vendored_repos, by_mod


def stdlib_users(root, apis):
    """(module, name) -> sorted modules of the stdlib itself that use the name.

    A module owns every file reachable from its module.jai through #load and internal
    #import. A use counts when the owner imports the providing module and does not declare
    the name itself. Tests are skipped.
    """
    base = os.path.join(root, "stdlib")
    files = {}
    for dp, dns, fns in os.walk(base):
        dns[:] = [d for d in dns if d not in ("tests", ".git")]
        for fn in fns:
            if fn.endswith(".jai"):
                full = os.path.join(dp, fn)
                r = parse_file(full)
                if r:
                    files[os.path.relpath(full, base)] = r
    by_mod = defaultdict(set)
    providers = defaultdict(set)
    for a in apis:
        by_mod[a["module"]].add(a["name"])
        providers[a["name"]].add(a["module"])
    mods = [
        os.path.dirname(r)
        for r in files
        if os.path.basename(r) == "module.jai"
        and os.path.dirname(r)
        and not r.startswith("internal" + os.sep)
    ]

    def edges(rel):
        f = files[rel]
        for ld in f["loads"]:
            yield norm(os.path.join(os.path.dirname(rel), ld))
        for _a, s, opt, _u in f["imports"]:
            if opt in ("file", "dir"):
                t = norm(os.path.join(os.path.dirname(rel), s))
                yield from (t, t + ".jai", os.path.join(t, "module.jai"))
            elif s.startswith("internal/"):
                yield from (s + ".jai", os.path.join(s, "module.jai"))

    users = defaultdict(set)
    for o in mods:
        start = os.path.join(o, "module.jai")
        seen, stack = set(), [start]
        while stack:
            r = stack.pop()
            if r in seen or r not in files:
                continue
            seen.add(r)
            stack.extend(edges(r))
        imps, aliases, tops = set(), {}, set()
        for r in seen:
            tops |= files[r]["tops"]
            for alias, s, opt, _u in files[r]["imports"]:
                if not opt and s in by_mod:
                    imps.add(s)
                    aliases[alias or os.path.basename(s)] = s
        for r in seen:
            for (name, qual, _c), _v in files[r]["uses"].items():
                if qual is not None:
                    m = aliases.get(qual)
                    cands = [m] if m and name in by_mod[m] else []
                elif name in tops:
                    cands = []
                else:
                    cands = [m for m in providers[name] if m in imps]
                for m in cands:
                    if m != o:
                        users[(m, name)].add(o)
    return {k: sorted(v) for k, v in users.items()}


def snippet(path, line):
    try:
        with open(path, "rb") as f:
            for i, text in enumerate(f, 1):
                if i == line:
                    return text.decode("utf-8", "replace").strip()[:200]
    except OSError:
        pass
    return ""


def main():
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    sources = os.environ.get("JACKET_SOURCES")
    if not sources:
        sys.exit(
            "JACKET_SOURCES must name the sources folder (it holds repos/ and inventory/)"
        )
    ap.add_argument("--root", default=ROOT, help="the jacket checkout")
    ap.add_argument("--sources", default=sources)
    ap.add_argument("--out", default=os.path.join(sources, "audit"))
    ap.add_argument(
        "--jacket", default=None, help="a jacket binary with `doc --emit-input`"
    )
    ap.add_argument("--refresh-apis", action="store_true")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) - 2))
    ap.add_argument(
        "--limit", type=int, default=0, help="only the first N repos (debugging)"
    )
    args = ap.parse_args()
    os.makedirs(args.out, exist_ok=True)
    apis_path = os.path.join(args.out, "apis.json")
    if args.refresh_apis or not os.path.exists(apis_path):
        jacket = args.jacket
        if not jacket or not os.path.exists(jacket):
            sys.exit(
                "listing the APIs needs a built jacket: build it with `cargo build -p jacket` and pass --jacket target/debug/jacket"
            )
        with tempfile.TemporaryDirectory() as work:
            apis = build_apis(args.root, jacket, work)
        json.dump(apis, open(apis_path, "w", encoding="utf-8"))
    apis = json.load(open(apis_path, encoding="utf-8"))
    names = frozenset(a["name"] for a in apis)
    repos = discover_repos(args.root, args.sources)
    if args.limit:
        repos = repos[: args.limit]
    print("%d apis, %d repos" % (len(apis), len(repos)), file=sys.stderr)
    results = {}
    with Pool(args.jobs, initializer=init_worker, initargs=(names,)) as pool:
        for n, (rid, res) in enumerate(
            pool.imap_unordered(
                scan_repo, [(r["id"], r["path"]) for r in repos], chunksize=1
            ),
            1,
        ):
            results[rid] = res
            if n % 100 == 0:
                print("scanned %d/%d" % (n, len(repos)), file=sys.stderr)
    acc, raw, vendored, by_mod = resolve(apis, repos, results, args)
    init_worker(names)
    susers = stdlib_users(args.root, apis)
    rmap = {r["id"]: r for r in repos}

    rows = []
    for a in apis:
        if a["generated_module"] or a["extension"] or a.get("generated_name"):
            continue
        e = acc.get((a["module"], a["name"]))
        rw = raw.get(a["name"])
        row = {
            "module": a["module"],
            "name": a["name"],
            "kind": a["kind"],
            "signature": a["signature"],
        }
        if e and e["uses"]:
            row["status"] = "cited"
            cites = sorted(
                e["cites"],
                key=lambda c: (
                    rmap[c[0]]["fork"],
                    rmap[c[0]]["commit"] is None,
                    not c[3],
                ),
            )
            chosen, seen = [], set()
            for rid, rel, line, _ in cites:
                if rid in seen:
                    continue
                seen.add(rid)
                r = rmap[rid]
                chosen.append(
                    {
                        "repo": r["url"],
                        "commit": r["commit"],
                        "path": rel,
                        "line": line,
                        "snippet": snippet(os.path.join(r["path"], rel), line),
                    }
                )
                if len(chosen) == 3:
                    break
            row["citations"] = chosen
            row["repos"] = len(e["repos"])
            row["repos_nonfork"] = sum(1 for x in e["repos"] if not rmap[x]["fork"])
            row["uses"] = e["uses"]
        elif e and e["amb_uses"]:
            row["status"] = "ambiguous"
            row["citations"] = []
            row["repos"] = 0
            row["repos_nonfork"] = 0
            row["uses"] = 0
        else:
            row["status"] = "uncited"
            row["citations"] = []
            row["repos"] = 0
            row["repos_nonfork"] = 0
            row["uses"] = 0
        row["ambiguous_repos"] = len(e["amb_repos"]) if e else 0
        row["ambiguous_uses"] = e["amb_uses"] if e else 0
        users = susers.get((a["module"], a["name"]), [])
        row["stdlib_users"] = users[:8]
        # used by other stdlib modules and by no public code: not an API of its own
        row["internal_only"] = row["status"] != "cited" and any(
            not u.startswith("Extensions") for u in users
        )
        # every row is public (private items are skipped when the API list is built)
        row["should_be_private"] = row["internal_only"]
        row["raw_name_uses"] = rw[0] if rw else 0
        row["raw_name_repos"] = len(rw[1]) if rw else 0
        rows.append(row)
    rows.sort(key=lambda r: (r["module"], r["name"]))
    with open(os.path.join(args.out, "stdlib-corpus.jsonl"), "w", encoding="utf-8") as f:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")
    json.dump(
        vendored, open(os.path.join(args.out, "vendored-repos.json"), "w", encoding="utf-8"), indent=1
    )
    write_summary(args, apis, rows, repos, vendored)


def write_summary(args, apis, rows, repos, vendored):
    mods = defaultdict(lambda: defaultdict(int))
    for r in rows:
        mods[r["module"]][r["status"]] += 1
    tot = defaultdict(int)
    for r in rows:
        tot[r["status"]] += 1
    skipped = defaultdict(int)
    for a in apis:
        if a["extension"]:
            skipped["Extensions (excluded)"] += 1
        elif a["generated_module"]:
            skipped["generated bindings (excluded)"] += 1
        elif a.get("generated_name"):
            skipped["generated ABI inside hand-written modules (excluded)"] += 1
    out = ["# Stdlib citation audit", ""]
    out.append(
        "Repos scanned: %d (%d corpus/upstream, %d repos/github); vendored and excluded: %d."
        % (
            len(repos),
            sum(1 for r in repos if r["source"] == "corpus/upstream"),
            sum(1 for r in repos if r["source"] == "repos/github"),
            len(vendored),
        )
    )
    out.append("")
    out.append(
        "APIs audited: %d. cited %d, ambiguous %d, uncited %d."
        % (len(rows), tot["cited"], tot["ambiguous"], tot["uncited"])
    )
    out.append(
        "Not audited: "
        + ", ".join("%s %d" % kv for kv in sorted(skipped.items()))
        + "."
    )
    out.append("")
    out.append("## Per module")
    out.append("")
    out.append("| module | cited | ambiguous | uncited |")
    out.append("|---|---:|---:|---:|")
    for m in sorted(mods, key=lambda m: (-mods[m]["uncited"], m)):
        c = mods[m]
        out.append(
            "| %s | %d | %d | %d |" % (m, c["cited"], c["ambiguous"], c["uncited"])
        )
    out.append("")
    out.append("## Most-used uncited APIs")
    out.append("")
    out.append(
        "Ranked by how often the bare name appears in non-vendored repos (member accesses and declarations excluded). "
        "A high count with no citation usually means the name is common user code, or a detection gap."
    )
    out.append("")
    out.append("| module | name | kind | name uses | repos |")
    out.append("|---|---|---|---:|---:|")
    unc = sorted(
        (r for r in rows if r["status"] == "uncited"), key=lambda r: -r["raw_name_uses"]
    )[:20]
    for r in unc:
        out.append(
            "| %s | %s | %s | %d | %d |"
            % (
                r["module"],
                r["name"],
                r["kind"],
                r["raw_name_uses"],
                r["raw_name_repos"],
            )
        )
    out.append("")
    out.append("## Vendored repositories")
    out.append("")
    for rid, v in sorted(vendored.items()):
        out.append(
            "- %s: %s%s"
            % (
                v["url"],
                ", ".join(v["modules"]) or "-",
                " + Preload.jai" if v["preload"] else "",
            )
        )
    with open(os.path.join(args.out, "summary.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
