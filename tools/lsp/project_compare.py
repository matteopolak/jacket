#!/usr/bin/env python3
"""Whole-project language-server check against `jaic -check` (tools/lsp/project_compare.py).

Opens each project the way an editor does (workspace folder, entry, every `.jai` file the program
loads), collects the error diagnostics the server gives for every file, and compares them with the
errors `jaic -check` reports for the same entry. Each project runs N times, optionally while CPU
hogs compete for the machine; results that differ between runs, hangs and server crashes are
findings too. A hang dumps the server's thread stacks and the request it was serving.

    python3 tools/lsp/project_compare.py --sets repo --runs 3
    python3 tools/lsp/project_compare.py --sets upstream --stress 4     # inside the corpus sandbox
    python3 tools/lsp/project_compare.py --project examples/sitegen --entry main.jai
"""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench.lsp_client import Client, MemoryLimit, ServerExited, Timeout, capabilities, file_uri
from corpus import upstream_manifest, upstream_sandbox
from lsp import compare
from toolkit.process import NEW_GROUP, kill_tree
import tomllib
from toolkit.repo import ROOT, cargo_target_dir

SETS = ("repo", "upstream")
KNOWN = ROOT / "tools/lsp/project-compare-known.json"
UPSTREAM = ROOT / "corpus/upstream"
# The compiler's own diagnostics: lints (`jailint`) and manifest problems are not what `jaic -check` reports.
COMPILER_SOURCE = "jaic"
ERROR = 1
# Case keys that change how a case compiles beyond what a project file can say (`-I` becomes `import-path`).
UNSUPPORTED_CASE_KEYS = ("setup", "copy", "link", "files", "only", "run_after", "disabled")
# Source that drives the compiler as a library: a build program.
BUILD_PROGRAM = re.compile(
    r"compiler_create_workspace|compiler_begin_intercept|add_build_file|add_build_string|set_build_options|get_build_options"
)
# `jaic` with `JAIC_DIAGNOSTICS=plain`: `path:line:col: error[code]: message`.
JAIC_ERROR = re.compile(r"^(?P<path>.+?):(?P<line>\d+):(?P<col>\d+): error(?:\[[^\]]*\])?: (?P<message>.*)$")
RETRY_CODES = (-32802, -32801, -32800)


@dataclass
class Project:
    """One program to check: the workspace `root`, the `entry` file, and how the server learns of it."""

    name: str
    set: str
    root: Path
    entry: Path
    # Folders `-I` named (the server learns them as `[project] import-path`).
    imports: list[Path] = field(default_factory=list)
    # A `jacket.toml` at `root` that names the entry already.
    own_toml: bool = False
    sandboxed: bool = False
    # A build program: it adds files while it runs, so the entry alone says nothing about its size.
    build: bool = False


def rel(path: Path) -> str:
    """`path` as the repository spells it: a corpus checkout linked from elsewhere keeps its `corpus/upstream` names."""
    for candidate in (Path(os.path.abspath(path)), path.resolve()):
        try:
            return candidate.relative_to(ROOT).as_posix()
        except ValueError:
            continue
    return path.as_posix()


# ---------------------------------------------------------------------------------- choosing projects

def toml_entries(text: str) -> list[str]:
    """The `[project] entry` names of a `jacket.toml` (a string or a list), or none without the table.

    >>> toml_entries('[project]\\nentry = ["a.jai", "b.jai"]\\n')
    ['a.jai', 'b.jai']
    >>> toml_entries('[lint]\\nx = 1\\n')
    []
    """
    try:
        entry = tomllib.loads(text).get("project", {}).get("entry", [])
    except tomllib.TOMLDecodeError:
        return []
    return [entry] if isinstance(entry, str) else [str(e) for e in entry]


def toml_imports(folder: Path, text: str) -> list[Path]:
    """The `[project] import-path` folders of the `jacket.toml` in `folder`, which the server reads too."""
    if not toml_entries(text):
        return []
    paths = tomllib.loads(text)["project"].get("import-path", [])
    return [(folder / p).resolve() for p in ([paths] if isinstance(paths, str) else paths)]


def toml_projects(folder: Path, set_name: str) -> list[Project]:
    """One project per entry of the `jacket.toml` in `folder`."""
    text = (folder / "jacket.toml").read_text(encoding="utf-8")
    imports = toml_imports(folder, text)
    return [Project(rel(folder / e), set_name, folder, folder / e, imports=imports, own_toml=True) for e in toml_entries(text)
            if (folder / e).is_file()]


def repo_projects() -> list[Project]:
    """The repository's own projects: every `jacket.toml` with a `[project]` table, each example's
    `main.jai`, and every example or stdlib test source that drives the compiler as a build program."""
    out: dict[Path, Project] = {}

    def add(project: Project):
        out.setdefault(project.entry.resolve(), project)

    for toml in sorted(ROOT.glob("docs/examples/**/jacket.toml")) + sorted(ROOT.glob("tools/lsp/fixtures/**/jacket.toml")):
        for project in toml_projects(toml.parent, "repo"):
            add(project)
    for folder in sorted(p for p in (ROOT / "examples").iterdir() if p.is_dir()):
        if (folder / "main.jai").is_file():
            add(Project(rel(folder / "main.jai"), "repo", folder, folder / "main.jai"))
    fixtures = ROOT / "tools/lsp/fixtures/graph/metaprogram"
    add(Project(rel(fixtures / "main.jai"), "repo", fixtures, fixtures / "main.jai"))
    sources = sorted((ROOT / "examples").rglob("*.jai")) + sorted(ROOT.glob("stdlib/*/tests/**/*.jai"))
    for path in sources:
        text = path.read_text(errors="replace", encoding="utf-8")
        # A module is imported by a program, never an entry; `driven` sources are run by the tests with arguments.
        if "/driven/" in path.as_posix() or "/modules/" in path.as_posix() or "#module_parameters" in text \
                or not BUILD_PROGRAM.search(text):
            continue
        examples = ROOT / "examples"
        root = examples / path.relative_to(examples).parts[0] if path.is_relative_to(examples) else path.parent
        add(Project(rel(path), "repo", root, path))
    return list(out.values())


def import_dirs(args: list[str]) -> list[str] | None:
    """The folders a case's `-I` arguments name, or None when it passes anything else.

    >>> import_dirs(['-I', '../..', '-I', 'x'])
    ['../..', 'x']
    >>> import_dirs(['-os', 'linux']) is None
    True
    """
    folders, i = [], 0
    while i < len(args):
        if args[i] == "-I" and i + 1 < len(args):
            folders.append(args[i + 1])
            i += 2
        else:
            return None
    return folders


def upstream_projects() -> list[Project]:
    """The reviewed upstream cases a project file can describe: no setup step, copy, link or driver,
    and only `-I` arguments. A case's repository folder is the workspace, its path the entry."""
    out: dict[Path, Project] = {}
    for case in upstream_manifest.cases(ROOT / "corpus/upstreams.json"):
        if case.get("review") == "pending" or any(k in case for k in UNSUPPORTED_CASE_KEYS):
            continue
        imports = import_dirs(case.get("args", []))
        entry = UPSTREAM / case["path"]
        if imports is None or not entry.is_file():
            continue
        out.setdefault(entry, Project(case["id"], "upstream", UPSTREAM / case["path"].split("/")[0], entry,
                                      imports=[(entry.parent / d).resolve() for d in imports], sandboxed=True,
                                      build=case["mode"] == "build" or "build" in case["id"]))
    return list(out.values())


# --------------------------------------------------------------------------------------- the compiler

def parse_errors(text: str, base: Path) -> list[dict]:
    """The errors in `jaic`'s plain diagnostics: file, 1-based line, message. A relative path is read
    from `base`, else from the home folder (a compiler in a sandbox may show it so), and links are followed.

    >>> parse_errors("/p/a.jai:3:7: error[x]: nope\\n/p/a.jai:3:9: note: n\\n", Path("/p"))
    [{'file': '/p/a.jai', 'line': 3, 'message': 'nope'}]
    """
    errors = []
    for line in text.splitlines():
        m = JAIC_ERROR.match(line.strip())
        if m:
            path = Path(m["path"])
            if not path.is_absolute():
                path = next((c / path for c in (base, Path.home()) if (c / path).exists()), base / path)
            errors.append({"file": os.path.realpath(path), "line": int(m["line"]), "message": m["message"]})
    return errors


def static_loads(entry: Path, root: Path) -> list[Path]:
    """The files `entry` loads, found by reading `#load` lines: the fallback when `jaic -deps` printed no list."""
    seen, queue = [], [entry.resolve()]
    while queue:
        path = queue.pop(0)
        if path in seen or not path.is_file():
            continue
        seen.append(path)
        for name in compare.LOAD.findall(path.read_text(errors="replace", encoding="utf-8")):
            queue.append((path.parent / name).resolve())
    return [p for p in seen if p.is_relative_to(root.resolve())]


def jaic_result(runner, project: Project, args) -> dict:
    """`jaic -check -no_dce -deps` over the entry: its exit code, errors and the project files it read.

    The server checks every body of the project's files, so `-no_dce` makes the compiler do too.
    """
    started = time.monotonic()
    code, out, err = runner.run([args.jaic, project.entry, "-check", "-no_dce", "-deps",
                                 *[x for d in project.imports for x in ("-I", d)]],
                                timeout=args.jaic_timeout, cwd=project.entry.parent)
    if code is None:
        return {"status": "timeout", "errors": [], "files": []}
    deps = [Path(line.strip()) for line in out.splitlines() if line.strip().endswith(".jai") and line.startswith("/")]
    root = project.root.resolve()
    files = sorted({p.resolve() for p in deps if p.is_file() and p.resolve().is_relative_to(root)})
    if project.entry.resolve() not in files:
        files = sorted({*files, *static_loads(project.entry, project.root)})
    status = "ok" if code == 0 else "errors" if code == 1 else "crash"
    return {"status": status, "code": code, "seconds": round(time.monotonic() - started, 2),
            "errors": parse_errors(out + "\n" + err, project.entry.parent), "files": [str(p) for p in files],
            "tail": "\n".join((out + err).strip().splitlines()[-6:])[-800:]}


# -------------------------------------------------------------------------------------- the server

def descendant_pids(pid: int) -> list[int]:
    """`pid` and every process below it."""
    table = subprocess.run(["ps", "-A", "-o", "pid=,ppid="], capture_output=True, text=True, encoding="utf-8").stdout
    children: dict[int, list[int]] = {}
    for line in table.splitlines():
        parts = line.split()
        if len(parts) == 2:
            children.setdefault(int(parts[1]), []).append(int(parts[0]))
    found, queue = [], [pid]
    while queue:
        current = queue.pop()
        found.append(current)
        queue += children.get(current, [])
    return found


def process_name(pid: int) -> str:
    out = subprocess.run(["ps", "-o", "comm=", "-p", str(pid)], capture_output=True, text=True, encoding="utf-8").stdout.strip()
    return Path(out).name


def dump_stacks(pid: int, limit: int = 30000) -> str:
    """The thread stacks of the language server below `pid` (a sandbox wrapper may sit above it), from
    the debugger or sampler this machine has; says which tool was missing otherwise."""
    server = next((p for p in descendant_pids(pid) if process_name(p) == "jailsp"), pid)
    if sys.platform == "darwin":
        commands = [["sample", str(server), "1"]]
    else:
        commands = [["gdb", "-p", str(server), "-batch", "-ex", "thread apply all bt"],
                    ["lldb", "-p", str(server), "--batch", "-o", "thread backtrace all"],
                    ["eu-stack", "-p", str(server)]]
    for command in commands:
        if not shutil.which(command[0]):
            continue
        try:
            out = subprocess.run(command, capture_output=True, text=True, timeout=60, encoding="utf-8")
        except subprocess.TimeoutExpired:
            continue
        if out.stdout.strip():
            return out.stdout[:limit]
    return f"no stack tool found for process {server} (tried {', '.join(c[0] for c in commands)})"


def settings_text(project: Project) -> tuple[Path, str] | None:
    """The `jacket.toml` the editor has for the project: none to add when the nearest one names the
    entry, else its text plus a `[project]` table with the entry and `-I` folders. The nearest file
    is the one the server finds above the project folder (a checkout inside another repository
    has that repository's), so the added text goes in its place."""
    root = project.root.resolve()
    config = next((d / "jacket.toml" for d in (root, *root.parents) if (d / "jacket.toml").is_file()),
                  root / "jacket.toml")
    existing = config.read_text(encoding="utf-8") if config.is_file() else ""
    if project.own_toml or toml_entries(existing):
        return None
    table = f"entry = [{json.dumps(os.path.relpath(project.entry.resolve(), config.parent))}]\n"
    if project.imports:
        table += f"import-path = [{', '.join(json.dumps(str(d)) for d in project.imports)}]\n"
    return config, f"{existing}\n[project]\n{table}"


class Watched(Client):
    """A `Client` that measures the memory of the server itself, not of the sandbox wrapper above it."""

    def rss_mib(self) -> float | None:
        server = next((p for p in descendant_pids(self.process.pid) if process_name(p) == "jailsp"), None)
        if server is None:
            return None
        out = subprocess.run(["ps", "-o", "rss=", "-p", str(server)], capture_output=True, text=True, encoding="utf-8").stdout.strip()
        return int(out) / 1024 if out.isdigit() else None


def server_log(client: Client, limit: int = 40) -> list[str]:
    """The last messages the server asked the editor to show or log."""
    with client.condition:
        notes = [m for _, m in client.notifications if m.get("method") in ("window/logMessage", "window/showMessage")]
    return [n["params"].get("message", "")[:300] for n in notes[-limit:]]


class Stuck(Exception):
    """The server stopped answering; `report` says where."""

    def __init__(self, report: dict):
        super().__init__(report["detail"])
        self.report = report


def error_items(items: list[dict]) -> list[dict]:
    """The compiler errors among `items` of a diagnostic report, file by file."""
    out = []
    for item in items:
        path = item["uri"]
        for d in item.get("items", []):
            if d.get("severity") == ERROR and d.get("source") == COMPILER_SOURCE:
                out.append({"uri": path, "line": d["range"]["start"]["line"] + 1, "code": d.get("code"),
                            "message": d["message"]})
    return out


def checking_states(client: Client) -> list[bool]:
    """`checking` of each `jai/programs` notification so far: whether background checks were queued or running.

    The caller holds `client.condition`.
    """
    return [m["params"]["checking"] for _, m in client.notifications if m.get("method") == "jai/programs"]


def wait_until_checked(client: Client, deadline: float) -> None:
    """Wait until the server says no background check is queued or running: until then it may still add errors
    (those of a build metaprogram), so what it answers now is not its answer. `Timeout` past `deadline`."""
    with client.condition:
        while (checking_states(client) or [True])[-1]:
            if client.closed:
                raise ServerExited(client.tail())
            left = deadline - time.monotonic()
            if left <= 0:
                raise Timeout("the server did not stop checking")
            client.condition.wait(min(left, 0.5))
            client.check_memory()


def settle_server(client: Client, ask, deadline: float) -> None:
    """Wait until the server, having read everything sent to it, says it is not checking.

    A `checking: false` it sent before it read the last `didOpen` says nothing about that file. It says its state
    between the messages it handles, so once a second request, sent after the first was answered, is answered
    too, whatever it says of the earlier messages has arrived."""
    for _ in range(2):
        ask("jai/stats", {})
    wait_until_checked(client, deadline)


class Refused(Exception):
    """The server answered a pull with a failure that does not ask for another try."""


def pull(ask, method: str, params: dict, deadline: float, pause=time.sleep) -> dict:
    """The result of a diagnostic pull, asked again for as long as the server says to; any other failure raises
    `Refused` with its text, so that it never reads as a report with no errors."""
    while True:
        response = ask(method, params)
        error = response.get("error")
        if not error:
            return response.get("result") or {}
        again = error.get("code") in RETRY_CODES and (error.get("data") or {}).get("retriggerRequest", True)
        if not again or time.monotonic() >= deadline:
            raise Refused(f"{method}: {error.get('code')} {error.get('message')}")
        pause(0.2)


def lsp_result(runner, project: Project, files: list[str], args) -> dict:
    """Opens `project` in the server as an editor does and returns the compiler errors it reports.

    Status `ok`, `timeout` (with `stacks` and the request in flight), `crash` or `refused` (a pull failed)."""
    started = time.monotonic()
    deadline = started + args.timeout
    command = [str(args.jailsp), "--stdio"]
    env = dict(os.environ, JAIC_STDLIB=str(ROOT / "stdlib"))
    wrapped, env = upstream_sandbox.confine(runner.sandbox, runner.scratch, command, env)
    uri_path: dict[str, str] = {}
    inflight = {"what": "starting"}
    client = Watched(wrapped, cwd=project.root, env=env, max_rss_mib=args.max_rss)

    def ask(method: str, params: dict):
        inflight["what"] = f"{method} {json.dumps(params)[:200]}"
        left = deadline - time.monotonic()
        try:
            _, response = client.request(method, params, max(left, 0.1))
        except Timeout:
            raise Stuck({"detail": f"no answer to {inflight['what']}", "request": inflight["what"],
                         "stacks": dump_stacks(client.process.pid), "log": client.tail()}) from None
        except MemoryLimit as e:
            raise Stuck({"detail": f"{e} while serving {inflight['what']}", "request": inflight["what"],
                         "stacks": dump_stacks(client.process.pid), "log": client.tail(), "memory": True}) from None
        return response

    def settle():
        inflight["what"] = "waiting for the server to stop checking"
        try:
            settle_server(client, ask, deadline)
        except Timeout:
            raise Stuck({"detail": f"no answer to {inflight['what']}", "request": inflight["what"],
                         "stacks": dump_stacks(client.process.pid), "log": client.tail()}) from None
        except MemoryLimit as e:
            raise Stuck({"detail": f"{e} while {inflight['what']}", "request": inflight["what"],
                         "stacks": dump_stacks(client.process.pid), "log": client.tail(), "memory": True}) from None

    # What each round was told, so that a run that loses an error says where.
    trace: list[dict] = []
    try:
        root_uri = file_uri(project.root)
        ask("initialize", {"processId": os.getpid(), "rootUri": root_uri, "capabilities": capabilities(True),
                           "workspaceFolders": [{"uri": root_uri, "name": project.root.name}],
                           "initializationOptions": {"programStatus": True}})
        client.notify("initialized", {})
        settings = settings_text(project)
        if settings:
            client.notify("textDocument/didOpen", {"textDocument": {"uri": file_uri(settings[0]), "languageId": "toml",
                                                                    "version": 1, "text": settings[1]}})
            # The server reads import folders from a saved manifest.
            client.notify("textDocument/didSave", {"textDocument": {"uri": file_uri(settings[0])}, "text": settings[1]})
        # The entry first, then the files it loads, as an editor that opened the program's main file and then
        # browsed into the rest.
        entry = str(project.entry.resolve())
        ordered = [entry] + [f for f in files if f != entry]
        for path in ordered:
            uri = file_uri(Path(path))
            uri_path[uri] = path
            client.notify("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": "jai", "version": 1,
                                                                    "text": Path(path).read_text(errors="replace", encoding="utf-8")}})
        errors, refreshes, rounds = [], 0, 0
        while True:
            rounds += 1
            settle()
            seen = len(client.server_requests)
            with client.condition:
                states = len(checking_states(client))
            items = []
            for path in ordered:
                uri = file_uri(Path(path))
                result = pull(ask, "textDocument/diagnostic", {"textDocument": {"uri": uri}}, deadline)
                items.append({"uri": uri, "items": result.get("items", [])})
                for related, report in (result.get("relatedDocuments") or {}).items():
                    items.append({"uri": related, "items": report.get("items", [])})
            items += pull(ask, "workspace/diagnostic", {"previousResultIds": []}, deadline).get("items", [])
            errors = error_items(items)
            errors = [dict(t) for t in {tuple(sorted(e.items())) for e in errors}]
            # An editor pulls again when the server says its answers moved: it may also have started checking
            # after the pulls began.
            settle()
            with client.condition:
                checked_again = any(checking_states(client)[states:])
            new = [m for _, m in client.server_requests[seen:] if m.get("method") == "workspace/diagnostic/refresh"]
            refreshes += len(new)
            with client.condition:
                told = checking_states(client)
            trace.append({"statesBefore": told[:states], "statesAfter": told[states:], "refreshes": len(new),
                          "errors": len(errors)})
            if not (new or checked_again) or rounds >= args.refresh_rounds:
                break
        by_file = [{"file": uri_path.get(e["uri"]) or e["uri"], "line": e["line"], "message": e["message"],
                    "code": e["code"]} for e in errors]
        return {"status": "ok", "errors": by_file, "seconds": round(time.monotonic() - started, 2),
                "refreshes": refreshes, "rounds": rounds, "trace": trace, "log": server_log(client)}
    except Refused as e:
        return {"status": "refused", "errors": [], "detail": str(e), "trace": trace,
                "seconds": round(time.monotonic() - started, 2)}
    except Stuck as stuck:
        return {"status": "memory" if stuck.report.get("memory") else "timeout", "errors": [],
                "seconds": round(time.monotonic() - started, 2), **stuck.report}
    except (ServerExited, MemoryLimit) as e:
        return {"status": "crash", "errors": [], "detail": str(e), "request": inflight["what"],
                "seconds": round(time.monotonic() - started, 2)}
    finally:
        client.finish(False)


# ------------------------------------------------------------------------------------- comparing

def lines_of(errors: list[dict], files: set[str]) -> set[tuple[str, int]]:
    return {(e["file"], e["line"]) for e in errors if e["file"] in files}


def disagreements(jaic: list[dict], lsp: list[dict], files: list[str]) -> dict:
    """Errors on a line only one side reports, among the files of the program.

    `jaic -check` stops at the type checker's first error and the server goes on, so the server's
    extra errors are only a disagreement when the compiler reports none; the compiler's own errors
    must always appear in the server."""
    scope = set(files)
    mine, theirs = lines_of(lsp, scope), lines_of(jaic, scope)
    return {
        "lsp_only": sorted(mine) if not jaic else [],
        "jaic_only": sorted(theirs - mine),
    }


def signature(run: dict) -> list:
    """What a run says, for comparing runs: the status and the sorted errors of both sides."""

    def both(side):
        return sorted((e["file"], e["line"], e["message"]) for e in side.get("errors", []))

    return [run["lsp"]["status"], run["jaic"]["status"], both(run["jaic"]), both(run["lsp"])]


def check_project(runner, project: Project, args) -> dict:
    """`args.runs` rounds of `jaic -check` and the server over `project`."""
    result = {"project": project.name, "set": project.set, "entry": rel(project.entry), "runs": []}
    for _ in range(args.runs):
        jaic = jaic_result(runner, project, args)
        files = jaic["files"]
        if jaic["status"] == "ok" and len(files) < 2 and project.set == "upstream" and not project.build \
                and not args.single_files:
            result["status"] = "skipped"
            result["detail"] = "loads no other project file"
            result["jaic"] = {k: jaic.get(k) for k in ("status", "code", "tail")}
            return result
        lsp = lsp_result(runner, project, files, args) if jaic["status"] in ("ok", "errors") else \
            {"status": "skipped", "errors": []}
        diff = disagreements(jaic["errors"], lsp["errors"], files) if lsp["status"] == "ok" else {}
        result["runs"].append({"jaic": jaic, "lsp": lsp, "diff": diff})
    result["files"] = len(result["runs"][0]["jaic"]["files"]) if result["runs"] else 0
    result["findings"] = findings(result, args)
    result["status"] = "failed" if result["findings"] else "agree"
    return result


def findings(result: dict, args) -> list[dict]:
    """The findings of a project's runs: `kind` is `lsp-only`, `jaic-only`, `hang`, `crash`, `lsp-refused`, `jaic-hang` or
    `unstable` (the runs differ), with the file and line where one applies."""
    out = []
    runs = result["runs"]
    for run in runs:
        if run["jaic"]["status"] == "timeout":
            out.append({"kind": "jaic-hang", "file": result["entry"], "line": 0})
        elif run["jaic"]["status"] == "crash":
            out.append({"kind": "jaic-crash", "file": result["entry"], "line": 0, "detail": run["jaic"]["tail"][-200:]})
        elif run["lsp"]["status"] in ("timeout", "crash", "memory", "refused"):
            kind = {"timeout": "hang", "crash": "crash", "memory": "memory", "refused": "lsp-refused"}[run["lsp"]["status"]]
            out.append({"kind": kind, "file": result["entry"], "line": 0, "detail": run["lsp"].get("detail", "")})
    for kind, name in (("lsp_only", "lsp-only"), ("jaic_only", "jaic-only")):
        for run in runs:
            for file, line in run.get("diff", {}).get(kind, []):
                out.append({"kind": name, "file": rel(Path(file)), "line": line})
    if len({json.dumps(signature(r)) for r in runs}) > 1:
        out.append({"kind": "unstable", "file": result["entry"], "line": 0,
                    "detail": f"{len({json.dumps(signature(r)) for r in runs})} different results in {len(runs)} runs"})
    unique = {}
    for f in out:
        unique.setdefault((f["kind"], f["file"], f["line"]), f)
    return list(unique.values())


def known_key(project: dict, finding: dict) -> str:
    return f"{project['entry']}|{finding['kind']}|{finding['file']}"


# ------------------------------------------------------------------------------------------ running

def start_stress(count: int) -> list[subprocess.Popen]:
    """`count` processes that keep a core busy, so the server's threads compete as on a loaded laptop.

    They run at the priority `jaic::priority` gives the server's background threads. Equal shares shake the order of
    answers, which is what the stress is for; hogs at normal priority starve the server's compiles instead, and
    large projects time out."""
    # A process ends when its standard input does: the pipe closes with this process, however it was ended.
    busy = ("import os, sys, threading\n"
            "if hasattr(os, 'nice'): os.nice(10)\n"
            "threading.Thread(target=lambda: (sys.stdin.buffer.read(), os._exit(0)), daemon=True).start()\n"
            "while True: pass")
    options = dict(NEW_GROUP)
    if os.name == "nt":
        options["creationflags"] = options.get("creationflags", 0) | subprocess.BELOW_NORMAL_PRIORITY_CLASS
    return [subprocess.Popen([sys.executable, "-c", busy], stdin=subprocess.PIPE, **options) for _ in range(count)]


class Boxed(compare.Runner):
    """`compare.Runner` for programs and the server: the sandbox reads the jaic and jailsp builds."""

    def use_sandbox(self):
        if upstream_sandbox.policy(self.args.no_sandbox):
            reads = upstream_sandbox.jaic_reads(str(self.args.jaic), ROOT / "stdlib", UPSTREAM)
            reads += [self.args.jailsp.resolve().parent.parent]
            if self.args.project:
                reads += [self.args.project.resolve(), *(Path(d).resolve() for d in self.args.imports)]
            self.sandbox = upstream_sandbox.make_sandbox(reads, [self.scratch])
        self.sandboxed = True

    def run(self, command, timeout, cwd=None):
        command, env = upstream_sandbox.confine(self.sandbox, self.scratch, [str(c) for c in command],
                                                dict(os.environ, JAIC_STDLIB=str(ROOT / "stdlib"),
                                                     JAIC_DIAGNOSTICS="plain"))
        try:
            p = subprocess.run(command, capture_output=True, text=True, timeout=timeout, cwd=cwd, env=env,
                               stdin=subprocess.DEVNULL, encoding="utf-8")
            return p.returncode, p.stdout, p.stderr
        except subprocess.TimeoutExpired:
            return None, "", "timeout"


def select(args) -> list[Project]:
    if args.project:
        folder = args.project.resolve()
        entry = (folder / args.entry).resolve()
        return [Project(rel(entry), "repo", folder, entry, own_toml=args.own_toml, sandboxed=args.confine,
                        imports=[(Path.cwd() / d).resolve() for d in args.imports])]
    chosen = []
    for name in args.sets.split(","):
        if name == "repo":
            chosen += repo_projects()
        elif name == "upstream":
            chosen += upstream_projects()
        elif name:
            raise SystemExit(f"unknown set {name}; choose from {', '.join(SETS)}")
    chosen = [p for p in chosen if not args.only or any(t in p.name or t in str(p.entry) for t in args.only)]
    index, count = (int(x) for x in args.shard.split("/"))
    return chosen[index - 1::count]


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--sets", default="repo", help=f"comma list of {', '.join(SETS)}")
    ap.add_argument("--project", type=Path, help="check one project folder instead of the sets (with --entry)")
    ap.add_argument("--entry", type=Path, default=Path("main.jai"))
    ap.add_argument("--import", dest="imports", action="append", default=[], metavar="DIR",
                    help="a module folder, as `jaic -I DIR` (with --project)")
    ap.add_argument("--confine", action="store_true", help="run the --project folder in the corpus sandbox, as an upstream project")
    ap.add_argument("--own-toml", action="store_true", help="the project's jacket.toml names the entry already")
    ap.add_argument("--jaic", type=Path, default=cargo_target_dir() / "release/jaic")
    ap.add_argument("--jailsp", type=Path, default=cargo_target_dir() / "release/jailsp")
    ap.add_argument("--runs", type=int, default=3, help="times each project is opened")
    ap.add_argument("--stress", type=int, default=0, metavar="K", help="K busy processes compete for the CPU")
    ap.add_argument("--timeout", type=int, default=180, help="seconds a project may take in the server")
    ap.add_argument("--jaic-timeout", type=int, default=120)
    ap.add_argument("--max-rss", type=int, default=6144, metavar="MIB", help="a server that grows past this is stopped and reported")
    ap.add_argument("--refresh-rounds", type=int, default=5, help="times the diagnostics are pulled again after a refresh request")
    ap.add_argument("--only", action="append", default=[], metavar="TEXT", help="only projects whose name or entry holds TEXT")
    ap.add_argument("--shard", default="1/1", help="I/N: every Nth project from the I-th")
    ap.add_argument("--jobs", type=int, default=1)
    ap.add_argument("--single-files", action="store_true", help="also check upstream entries that load no other file")
    ap.add_argument("--out", type=Path, help="write reports.jsonl and summary.json here")
    ap.add_argument("--update-known", action="store_true", help="rewrite project-compare-known.json with what was found")
    ap.add_argument("--no-sandbox", action="store_true", help="run upstream projects unconfined (CI only)")
    args = ap.parse_args()
    args.jaic, args.jailsp = args.jaic.resolve(), args.jailsp.resolve()
    for tool in (args.jaic, args.jailsp):
        if not tool.exists():
            raise SystemExit(f"missing {tool}")
    projects = select(args)
    hogs = start_stress(args.stress)
    plain, boxed = Boxed(args), Boxed(args)
    if any(p.sandboxed for p in projects):
        boxed.use_sandbox()

    def work(project: Project) -> dict:
        try:
            result = check_project(boxed if project.sandboxed else plain, project, args)
        except Exception as e:  # a harness fault is reported, not allowed to hide the rest
            result = {"project": project.name, "set": project.set, "entry": rel(project.entry), "status": "failed",
                      "runs": [], "findings": [{"kind": "harness-error", "file": rel(project.entry), "line": 0,
                                                "detail": f"{type(e).__name__}: {e}"}]}
        print(f"{result['status']:8} {result['entry']}" + "".join(
            f"\n         {f['kind']} {f['file']}:{f['line']} {f.get('detail', '')}" for f in result.get("findings", [])), flush=True)
        return result

    try:
        with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
            results = list(pool.map(work, projects))
    finally:
        for h in hogs:
            kill_tree(h)
            h.wait()
        shutil.rmtree(plain.scratch, ignore_errors=True)
        shutil.rmtree(boxed.scratch, ignore_errors=True)

    known = set(json.loads(KNOWN.read_text(encoding="utf-8"))) if KNOWN.exists() else set()
    found = {known_key(r, f): (r, f) for r in results for f in r.get("findings", [])}
    new = sorted(k for k in found if k not in known)
    checked = {r["entry"] for r in results if r["status"] != "skipped"}
    stale = sorted(k for k in known if k.split("|")[0] in checked and k not in found)
    for k in new:
        print(f"NEW {k} {found[k][1].get('detail', '')}")
    for k in stale:
        print(f"no longer found (remove from project-compare-known.json): {k}")
    counts: dict[str, int] = {}
    for r in results:
        counts[r["status"]] = counts.get(r["status"], 0) + 1
    kinds: dict[str, int] = {}
    for _, f in found.values():
        kinds[f["kind"]] = kinds.get(f["kind"], 0) + 1
    summary = {"projects": len(results), "statuses": counts, "findings": kinds, "new": len(new), "stale": len(stale)}
    print(json.dumps(summary))
    if args.out:
        args.out.mkdir(parents=True, exist_ok=True)
        with open(args.out / "reports.jsonl", "w", encoding="utf-8") as f:
            for r in results:
                f.write(json.dumps(r) + "\n")
        (args.out / "summary.json").write_text(json.dumps(summary, indent=1), encoding="utf-8")
    if args.update_known:
        keep = {k for k in known if k.split("|")[0] not in checked}
        KNOWN.write_text(json.dumps(sorted(keep | set(found)), indent=1) + "\n", encoding="utf-8")
    return 1 if new else 0


if __name__ == "__main__":
    sys.exit(main())
