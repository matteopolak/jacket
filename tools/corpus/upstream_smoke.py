#!/usr/bin/env python3
"""Build pinned open-source Jai projects with their own entry points and run them headlessly.

Checks are the `smoke` lists of corpus/upstreams.json (docs/maintainers/tools/upstream-corpus.md). Each runs in a
scratch copy of its project under corpus/upstream, so a build that writes into its tree never
changes the pinned sources. Exits 1 when a check that was not skipped fails, or passes though it lists
an `expected_failure`.

A check's `setup` takes the `edit` and `append` entries of a case's (no commands), and its steps run in order.
Step kinds are `jaic` (`outputs` must exist; `contains`, `ordered`, `not_contains`), `run` (the default;
`stdin`, `exit`), `gui` (still running after `seconds`, with a changed screen), `serve` (a free port as
`{port}`, then `get`) and `lsp`. `needs`, `only` and `skip` limit steps, and a check with no steps is a
documented skip. A server, editor or game needs `serve` or `gui`, never a bare `run`. `expected_failure`
(`reason` and `output_contains`, or a map by platform) reports a matching failure as `xfail`; a pass is then
`XPASS` and fails until the entry is removed.
"""



import argparse
import contextlib
import dataclasses
from decimal import Decimal
import json
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from corpus import setup_edits, upstream_manifest
from fetch_upstreams import link_folder
from stdlib.case_capabilities import user_deferred_reason
import corpus.upstream_sandbox as usb
from toolkit.process import NEW_GROUP, stop_tree
from toolkit.repo import ROOT
from repo_output import host_platform, mark_upstream_standalone, output_dir, upstream_root
from toolkit.cli import add_jaic_argument

UPSTREAM = upstream_root()
CHECKS = upstream_manifest.MANIFEST
WINDOWS = sys.platform == "win32"
STDLIB = ROOT / "stdlib"  # replaced by $JAIC_STDLIB in main()


class Failure(Exception):
    pass


def confined(ctx, argv, env, loopback=False):
    """The command and environment to run an upstream program under: inside the check's sandbox
    (no network, writes only to its working copy) unless the run is unconfined. `loopback` lets a
    server and its client talk; X11 on Linux needs it for the display socket."""
    boxes = ctx.get("boxes")
    if not boxes:
        return argv, env
    base = next(iter(boxes.values()))
    # Kept for the whole check: a Windows container and its folder grants are made once.
    box = boxes.get(loopback) or boxes.setdefault(loopback, dataclasses.replace(base, loopback=loopback))
    return usb.confine(box, ctx["work"] / ".scratch", argv, env)


def tail(text, lines=25):
    return "\n".join(text.strip().splitlines()[-lines:])


def expand(argv, ctx):
    """Substitute {jaic} and {python}; a program name that is only found with `.exe` on Windows."""
    out = []
    for a in argv:
        out.append(
            a.replace("{jaic}", ctx["jaic"])
            .replace("{python}", sys.executable)
            .replace("{work}", str(ctx["work"]))
        )
    prog = out[0]
    if (
        WINDOWS
        and not prog.lower().endswith(".exe")
        and not Path(ctx["cwd"], prog).exists()
        and Path(ctx["cwd"], prog + ".exe").exists()
    ):
        out[0] = prog + ".exe"
    if not os.path.isabs(out[0]) and (
        "/" in out[0] or "\\" in out[0] or Path(ctx["cwd"], out[0]).exists()
    ):
        out[0] = str(Path(ctx["cwd"], out[0]).resolve())
    return out


def check_output(text, step, label):
    for needle in step.get("contains", []):
        if needle not in text:
            raise Failure(f"{label}: output lacks {needle!r}\n{tail(text)}")
    last = 0
    for needle in step.get("ordered", []):
        at = text.find(needle, last)
        if at < 0:
            raise Failure(
                f"{label}: output lacks {needle!r} after offset {last}\n{tail(text)}"
            )
        last = at + len(needle)
    for needle in step.get("not_contains", []):
        if needle in text:
            raise Failure(f"{label}: output has {needle!r}\n{tail(text)}")

    for name, expected in step.get("summary_counts", {}).items():
        # Parse one complete summary row, not a substring or the presence of zero.
        prefix = re.compile(r"^[ \t]*" + re.escape(name) + r"[ \t]*:")
        rows = [line for line in text.splitlines() if prefix.match(line)]
        pattern = re.compile(
            r"[ \t]*"
            + re.escape(name)
            + r"[ \t]*:[ \t]*(\d+)[ \t]*\([ \t]*(\d+(?:\.\d+)?)[ \t]*%[ \t]*\)[ \t]*"
        )
        match = pattern.fullmatch(rows[0]) if len(rows) == 1 else None
        if match is None:
            raise Failure(
                f"{label}: expected exactly one valid {name!r} summary row\n{tail(text)}"
            )
        actual = (int(match[1]), Decimal(match[2]))
        wanted = (expected["count"], Decimal(str(expected["percent"])))
        if actual != wanted:
            raise Failure(
                f"{label}: {name} summary count/percent {actual}, expected {wanted}\n{tail(text)}"
            )


def run_step(step, ctx):
    argv = expand(step["argv"], ctx)
    env = {**ctx["env"], **step.get("env", {})}
    argv, env = confined(ctx, argv, env)
    try:
        done = subprocess.run(
            argv,
            cwd=ctx["cwd"],
            env=env,
            input=step.get("stdin", ""),
            capture_output=True,
            text=True,
            errors="replace",
            timeout=step.get("timeout", 300), encoding="utf-8",
        )
    except subprocess.TimeoutExpired as e:
        raise Failure(
            f"{' '.join(argv[:3])}: timed out after {step.get('timeout', 300)}s\n"
            f"{tail((e.stdout or b'').decode(errors='replace') if isinstance(e.stdout, bytes) else (e.stdout or ''))}"
        )
    text = done.stdout + done.stderr
    want = step.get("exit", 0)
    if done.returncode != want:
        raise Failure(
            f"{' '.join(argv[:3])}: exit {done.returncode}, expected {want}\n{tail(text)}"
        )
    check_output(text.replace("\r\n", "\n"), step, " ".join(argv[:3]))
    for name in step.get("outputs", []):
        if not any(Path(ctx["cwd"], n).exists() for n in (name, name + ".exe")):
            where = Path(ctx["cwd"], name).parent
            listing = (
                ", ".join(sorted(n.name for n in where.iterdir()))
                if where.is_dir()
                else "no such directory"
            )
            raise Failure(
                f"{name}: not produced (the build said:\n{tail(text)}\n{where} holds: {listing})"
            )
    return text


# --- Screenshots ------------------------------------------------------------------------------
# Comparing the screen before and after the program starts proves it drew something, whatever the
# desktop or wallpaper looks like.


def read_bmp(path):
    data = Path(path).read_bytes()
    offset = struct.unpack_from("<I", data, 10)[0]
    width, height, _, bpp = struct.unpack_from("<iiHH", data, 18)
    top_down = height < 0
    height = abs(height)
    step = bpp // 8
    stride = (width * step + 3) & ~3
    return width, height, bpp, data, offset, stride, top_down


def sample_bmp(path, cols=96, rows=54):
    width, height, bpp, data, offset, stride, top_down = read_bmp(path)
    if bpp not in (24, 32):
        raise Failure(f"unsupported bitmap depth {bpp}")
    step = bpp // 8
    out = []
    for r in range(rows):
        y = r * height // rows
        row = y if top_down else height - 1 - y
        base = offset + row * stride
        for c in range(cols):
            x = c * width // cols
            out.append(bytes(data[base + x * step : base + x * step + 3]))
    return out


def sample_xwd(path, cols=96, rows=54):
    data = Path(path).read_bytes()
    h = struct.unpack_from(">25I", data, 0)
    header, width, height, bpp, stride, ncolors = h[0], h[4], h[5], h[11], h[12], h[19]
    base = header + ncolors * 12
    step = bpp // 8
    out = []
    for r in range(rows):
        y = r * height // rows
        for c in range(cols):
            x = c * width // cols
            at = base + y * stride + x * step
            out.append(bytes(data[at : at + step]))
    return out


def capture(dest):
    """Save the whole screen; returns a function that reads it as sampled pixels, or None."""
    try:
        if sys.platform == "darwin":
            path = dest.with_suffix(".bmp")
            subprocess.run(
                ["screencapture", "-x", "-t", "bmp", str(path)], check=True, timeout=60
            )
            return lambda: sample_bmp(path)
        if WINDOWS:
            path = dest.with_suffix(".bmp")
            script = (
                "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;"
                "$b=[Windows.Forms.SystemInformation]::VirtualScreen;"
                "$bmp=New-Object Drawing.Bitmap $b.Width,$b.Height;"
                "$g=[Drawing.Graphics]::FromImage($bmp);"
                "$g.CopyFromScreen($b.Location,[Drawing.Point]::Empty,$b.Size);"
                f"$bmp.Save('{path}',[Drawing.Imaging.ImageFormat]::Bmp)"
            )
            subprocess.run(
                ["powershell", "-NoProfile", "-Command", script],
                check=True,
                timeout=120,
            )
            return lambda: sample_bmp(path)
        path = dest.with_suffix(".xwd")
        with open(path, "wb") as f:
            subprocess.run(
                ["xwd", "-root", "-silent"], check=True, stdout=f, timeout=60
            )
        return lambda: sample_xwd(path)
    except (OSError, subprocess.SubprocessError, Failure) as e:
        print(f"    screenshot unavailable: {e}")
        return None


def read_pipe_text(path):
    try:
        return Path(path).read_text(errors="replace", encoding="utf-8")
    except OSError:
        return ""


# Atoms every window manager creates. An X server of its own (Xvfb) has none, and a program that
# looks them up without creating them (`XInternAtom(..., only_if_exists)`) is sent atom 0, which the
# server rejects with `BadAtom`.
DESKTOP_ATOMS = (
    "UTF8_STRING", "CLIPBOARD", "TARGETS", "MULTIPLE", "INCR",
    "WM_PROTOCOLS", "WM_DELETE_WINDOW",
    "_NET_WM_NAME", "_NET_WM_ICON_NAME", "_NET_WM_ICON", "_NET_WM_STATE",
    "_NET_WM_STATE_FULLSCREEN", "_NET_WM_STATE_MAXIMIZED_HORZ", "_NET_WM_STATE_MAXIMIZED_VERT",
    "_NET_WM_STATE_DEMANDS_ATTENTION",
)


@contextlib.contextmanager
def desktop_atoms():
    """Create `DESKTOP_ATOMS` on the X server of `$DISPLAY`, and keep them for the whole block.

    The server forgets its atoms when its last client disconnects (Xvfb without `-noreset`), so
    the connection stays open to the end of the block. Does nothing without a display or libX11.

    ```python
    with desktop_atoms():
        run_program_that_opens_a_window()
    ```
    """
    import ctypes

    x11 = None
    display = None
    if os.environ.get("DISPLAY") and sys.platform.startswith("linux"):
        try:
            x11 = ctypes.CDLL("libX11.so.6")
        except OSError:
            x11 = None
    if x11 is not None:
        x11.XOpenDisplay.restype = ctypes.c_void_p
        x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
        x11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
        x11.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
        x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
        display = x11.XOpenDisplay(None)
    if display:
        for name in DESKTOP_ATOMS:
            x11.XInternAtom(display, name.encode(), 0)
        x11.XSync(display, 0)
    try:
        yield
    finally:
        if display:
            x11.XCloseDisplay(display)


def gui_step(step, ctx):
    """Start a windowed program, let it run, require it to stay up and draw, then stop it."""
    with desktop_atoms():
        return run_gui_step(step, ctx)


def run_gui_step(step, ctx):
    argv = expand(step["argv"], ctx)
    env = {**ctx["env"], **step.get("env", {})}
    if not WINDOWS:
        # Keep the program's settings out of the real home directory.
        home = ctx["work"] / "home"
        home.mkdir(exist_ok=True)
        env.update(
            HOME=str(home),
            CFFIXED_USER_HOME=str(home),
            XDG_CONFIG_HOME=str(home / ".config"),
            XDG_DATA_HOME=str(home / ".local/share"),
            XDG_CACHE_HOME=str(home / ".cache"),
        )
    log = ctx["work"] / "gui.log"
    shots = ctx["shots"]
    # Software OpenGL for Windows runners: Windows looks for opengl32.dll beside the program first.
    for dll in ctx["dlls"]:
        target = Path(argv[0]).parent / dll.name
        if not target.exists():
            shutil.copyfile(dll, target)
    before = (
        capture(shots / f"{ctx['id']}-before") if step.get("screenshot", True) else None
    )
    base = before() if before else None
    argv, env = confined(ctx, argv, env, loopback=sys.platform.startswith("linux"))
    with open(log, "wb") as out:
        proc = subprocess.Popen(
            argv,
            cwd=ctx["cwd"],
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=out,
            stderr=subprocess.STDOUT,
            **NEW_GROUP,  # own group: stop_tree also stops what it starts (the chess UI's engine child)
        )
    try:
        seconds = step.get("seconds", 8)
        deadline = time.time() + seconds
        while time.time() < deadline:
            if proc.poll() is not None:
                break
            time.sleep(0.25)
        if proc.poll() is not None and not (
            step.get("may_exit") and proc.returncode == 0
        ):
            raise Failure(
                f"{argv[0]}: exited with {proc.returncode} after {seconds - (deadline - time.time()):.1f}s\n"
                f"{tail(read_pipe_text(log))}"
            )
        if before:
            after = capture(shots / f"{ctx['id']}-after")
            if after:
                now = after()
                changed = sum(1 for a, b in zip(base, now) if a != b) / len(now)
                colors = len(set(now))
                print(f"    screen: {changed:.1%} of samples changed, {colors} colors")
                if changed < step.get("min_changed", 0.005) or colors < 4:
                    raise Failure(
                        f"{argv[0]}: the screen did not change ({changed:.2%} changed, {colors} colors)"
                    )
    finally:
        stop_tree(proc)
    text = read_pipe_text(log).replace("\r\n", "\n")
    check_output(text, step, argv[0])
    return text


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def serve_step(step, ctx):
    """Start a server, fetch URLs from it, and check the bodies."""
    port = step.get("port") or free_port()
    argv = [a.replace("{port}", str(port)) for a in expand(step["argv"], ctx)]
    log = ctx["work"] / "serve.log"
    argv, env = confined(
        ctx, argv, {**ctx["env"], **step.get("env", {})}, loopback=True
    )
    with open(log, "wb") as out:
        proc = subprocess.Popen(
            argv,
            cwd=ctx["cwd"],
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=out,
            stderr=subprocess.STDOUT,
            **NEW_GROUP,
        )
    try:
        deadline = time.time() + step.get("timeout", 30)
        body = None
        while time.time() < deadline:
            if proc.poll() is not None:
                raise Failure(
                    f"{argv[0]}: exited with {proc.returncode}\n{tail(read_pipe_text(log))}"
                )
            try:
                url = f"http://127.0.0.1:{port}{step.get('get', '/')}"
                with urllib.request.urlopen(url, timeout=5) as r:
                    body = r.read().decode(errors="replace")
                    status = r.status
                break
            except OSError:
                time.sleep(0.5)
        if body is None:
            raise Failure(
                f"{argv[0]}: no answer on port {port}\n{tail(read_pipe_text(log))}"
            )
        if status != step.get("status", 200):
            raise Failure(f"{argv[0]}: HTTP {status}")
        check_output(body, step, "response")
        return body
    finally:
        stop_tree(proc)


def lsp_step(step, ctx):
    """Send `initialize` over stdio and read the server's reply."""
    argv = expand(step["argv"], ctx)
    request = json.dumps(
        {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"processId": None, "rootUri": None, "capabilities": {}},
        }
    )
    shutdown = json.dumps({"jsonrpc": "2.0", "id": 2, "method": "shutdown"})

    def frame(s):
        return f"Content-Length: {len(s.encode())}\r\n\r\n{s}".encode()

    argv, env = confined(ctx, argv, ctx["env"])
    proc = subprocess.Popen(
        argv,
        cwd=ctx["cwd"],
        env=env,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        **NEW_GROUP,
    )
    try:
        proc.stdin.write(frame(request) + frame(shutdown))
        proc.stdin.flush()
        replies = []
        for _ in range(20):
            header = b""
            while not header.endswith(b"\r\n\r\n"):
                c = proc.stdout.read(1)
                if not c:
                    raise Failure(
                        f"{argv[0]}: closed without answering\n{tail(proc.stderr.read().decode(errors='replace'))}\n"
                        f"{tail(chr(10).join(replies))}"
                    )
                header += c
            length = int(header.split(b"Content-Length:")[1].split(b"\r\n")[0])
            text = proc.stdout.read(length).decode(errors="replace")
            replies.append(text)
            if (
                '"id": 1' in text or '"id":1' in text
            ):  # the reply to `initialize`, after any log messages
                check_output(text, step, "initialize response")
                return text
        raise Failure(
            f"{argv[0]}: no reply to initialize\n{tail(chr(10).join(replies))}"
        )
    finally:
        stop_tree(proc)


STEPS = {"run": run_step, "gui": gui_step, "serve": serve_step, "lsp": lsp_step}


def unavailable_decision(check, plat):
    """Return (accounting status, reason), or None when execution is required."""
    if check.get("disabled"):
        return "disabled", check["disabled"]
    deferred = user_deferred_reason(check, plat.split("-")[0])
    if deferred:
        return "platform_unavailable", deferred
    skips = check.get("skip", {})
    if plat in skips or "*" in skips:
        return "skip", skips.get(plat) or skips["*"]
    if "only" in check and plat not in check["only"]:
        return "skip", check.get("only_reason", "not supported on this platform")
    return None


def expected_failure(check, plat):
    """The check's `expected_failure` for `plat`, or None.

    The field is `{"reason", "output_contains"}`, or a map from platform name (or "*") to that.
    """
    entry = check.get("expected_failure")
    if entry and "reason" not in entry:
        entry = entry.get(plat) or entry.get("*")
    return entry


def judge(check, plat, failure):
    """Settle one run into (status, note); `failure` is the failure text, or None when it passed.

    A check with an expected failure is `xfail` while it fails with the recorded output, `FAIL` when
    it fails differently, and `XPASS` (a job failure) once it passes.
    """
    expected = expected_failure(check, plat)
    if expected is None:
        return ("pass", "") if failure is None else ("FAIL", failure.splitlines()[0])
    if failure is None:
        return "XPASS", "passes now; remove its expected_failure entry"
    if expected["output_contains"] in failure:
        return "xfail", expected["reason"]
    return "FAIL", (
        f"failed differently than expected ({expected['output_contains']!r} not in the output): "
        + failure.splitlines()[0]
    )


def skip_reason(check, plat):
    decision = unavailable_decision(check, plat)
    return decision[1] if decision else None


def link_projects(work, names):
    """Make the pinned projects `names` visible in `work`: a link, or a copy where Windows lacks the
    privilege to create one."""
    for name in names:
        link_folder(work / name, UPSTREAM / name, junction=True)


def apply_setup(check, work):
    """Applies the `setup` edits of a check to the scratch copy of its project in `work`."""
    for edit in check.get("setup", []):
        setup_edits.apply(edit, work / check["project"], work)


def run_check(check, args, plat, shots):
    work = Path(tempfile.mkdtemp(prefix=f"smoke-{check['id']}-"))
    step_results = []
    boxes = {}

    def record_step(index, step, status, reason=None):
        step_results.append(
            {
                "index": index,
                "name": step.get("name") or step["argv"][0],
                "status": status,
                "passed": True if status == "pass" else None,
                "reason": reason,
            }
        )

    try:
        for name in [check["project"], *check.get("copy", []), *check.get("link", [])]:
            if not (UPSTREAM / name).is_dir():
                raise Failure(f"upstream repository {name} was not fetched (tools/fetch_upstreams.py)")
        for name in [check["project"], *check.get("copy", [])]:
            shutil.copytree(UPSTREAM / name, work / name, symlinks=True)
        link_projects(work, check.get("link", []))
        apply_setup(check, work)
        for dest, source in check.get("files", {}).items():
            shutil.copyfile(ROOT / source, work / dest)
        # Files only some platforms need, from the built native libraries (`{native_libs}`): the
        # corpus has the text of a project, not its prebuilt binaries.
        for dest, source in check.get("platform_files", {}).get(plat, {}).items():
            target = work / dest
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(
                source.replace("{native_libs}", os.environ.get("JAIC_NATIVE_LIBS", "")),
                target,
            )
        cwd = work / check["project"] / check.get("dir", "")
        env = dict(os.environ)
        env.update(check.get("env", {}))
        ctx = {
            "jaic": str(Path(args.jaic).resolve()),
            "work": work,
            "cwd": cwd,
            "env": env,
            "shots": shots,
            "id": check["id"],
            "dlls": args.dlls,
            "boxes": boxes,
        }
        if args.confine:
            (work / ".scratch").mkdir()
            extra = [Path(args.dlls[0]).parent] if args.dlls else []
            extra += args.runtime_dirs
            if sys.platform.startswith("linux"):
                extra += [p for p in (Path("/tmp/.X11-unix"),) if p.exists()]
                if os.environ.get("XAUTHORITY"):
                    extra.append(Path(os.environ["XAUTHORITY"]))
            boxes[False] = usb.make_sandbox(
                [
                    *usb.jaic_reads(ctx["jaic"], STDLIB, UPSTREAM, env),
                    *extra,
                ],
                [work],
            )
        for index, step in enumerate(check["steps"]):
            kind = step.get("kind", "run")
            if "only" in step and plat not in step["only"]:
                record_step(
                    index,
                    step,
                    "skip",
                    step.get("only_reason")
                    or "step restricted to " + ", ".join(step["only"]),
                )
                continue
            deferred = user_deferred_reason(step, plat.split("-")[0])
            if deferred:
                print(
                    f"    PLATFORM_UNAVAILABLE {step.get('name') or step['argv'][0]}: {deferred}"
                )
                record_step(index, step, "platform_unavailable", deferred)
                continue
            if "not_in_ci" in step and os.environ.get("GITHUB_ACTIONS"):
                print(f"    -- {step.get('name')}: skipped on CI: {step['not_in_ci']}")
                record_step(index, step, "skip", step["not_in_ci"])
                continue
            if time.strftime("%A") in step.get("not_on", []):
                print(
                    f"    -- {step.get('name')}: skipped on {time.strftime('%A')}: {step['not_on_reason']}"
                )
                record_step(index, step, "skip", step["not_on_reason"])
                continue
            if kind == "jaic":
                step = {
                    **step,
                    "argv": ["{jaic}", *step["argv"]],
                    "outputs": step.get("outputs", []),
                }
                kind = "run"
            if "needs" in step and not any(
                Path(ctx["cwd"], step.get("cwd", ""), n).exists()
                for n in (step["needs"], step["needs"] + ".exe")
            ):
                print(
                    f"    -- {step.get('name') or step['argv'][0]}: no executable was built (it ran at compile time)"
                )
                record_step(
                    index,
                    step,
                    "compile_time_only",
                    "no executable was built; existing compile-time execution path",
                )
                continue
            label = step.get("name") or " ".join(step["argv"][:4])
            started = time.time()
            text = STEPS[kind](step, {**ctx, "cwd": ctx["cwd"] / step.get("cwd", "")})
            print(f"    ok {label} ({time.time() - started:.0f}s)", flush=True)
            record_step(index, step, "pass")
            if args.verbose:
                print(tail(text or "", 40))
        return step_results
    finally:
        for box in boxes.values():
            box.close()
        shutil.rmtree(work, ignore_errors=True)


def main():
    global STDLIB
    mark_upstream_standalone(UPSTREAM)
    ap = argparse.ArgumentParser(description=__doc__)
    add_jaic_argument(ap, required=True, type=str)
    ap.add_argument("--platform", default=host_platform())
    ap.add_argument(
        "--filter",
        action="append",
        default=[],
        help="only checks whose id contains this",
    )
    ap.add_argument("--screenshots", default=str(output_dir("smoke-screenshots")))
    ap.add_argument("--checks", default=str(CHECKS))
    ap.add_argument(
        "--report",
        type=Path,
        help="write per-case results and separate unavailable counts as JSON",
    )
    ap.add_argument(
        "--dlls",
        default=None,
        help="a directory of DLLs (Mesa's opengl32.dll) copied beside windowed programs",
    )
    ap.add_argument(
        "--no-sandbox",
        action="store_true",
        help="run the upstream programs unconfined (they are unreviewed third-party code; "
        "outside CI this must be asked for)",
    )
    ap.add_argument("--list", action="store_true")
    ap.add_argument(
        "--verbose", "-v", action="store_true", help="print each step's output"
    )
    ap.add_argument(
        "--projects",
        action="store_true",
        help="print the corpus repositories the checks use",
    )
    args = ap.parse_args()
    args.dlls = sorted(Path(args.dlls).glob("*.dll")) if args.dlls else []
    checks = upstream_manifest.smoke_checks(Path(args.checks))
    if args.filter:
        checks = [c for c in checks if any(f in c["id"] for f in args.filter)]
    if args.projects:
        names = sorted(
            {
                n
                for c in checks
                for n in [c["project"], *c.get("copy", []), *c.get("link", [])]
            }
        )
        print(" ".join(n.replace("--", "/", 1) for n in names))
        return 0
    if args.list:
        for c in checks:
            decision = unavailable_decision(c, args.platform)
            print(c["id"], " ".join(decision) if decision else "required")
            if decision is None:
                for index, step in enumerate(c["steps"]):
                    if "only" in step and args.platform not in step["only"]:
                        continue
                    deferred = user_deferred_reason(step, args.platform.split("-")[0])
                    if deferred:
                        print(
                            f"  step {index} {step.get('name') or step['argv'][0]} platform_unavailable {deferred}"
                        )
        return 0
    if args.platform != host_platform():
        ap.error("third-party native execution requires the actual host platform")
    try:
        args.confine = usb.policy(args.no_sandbox)
    except usb.Unsandboxed as e:
        ap.error(str(e))
    if not os.environ.get("JAIC_NATIVE_LIBS") and sys.platform in (
        "darwin",
        "linux",
        "win32",
    ):
        from native_libs import build_native_libs

        plat = args.platform if WINDOWS else None
        if build_native_libs.missing(plat):
            subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "tools/native_libs/build_native_libs.py"),
                    "--missing",
                    *(["--platform", plat] if plat else []),
                ],
                check=True,
            )
        os.environ["JAIC_NATIVE_LIBS"] = str(build_native_libs.output_dir(plat))
    shots = Path(args.screenshots)
    shots.mkdir(parents=True, exist_ok=True)
    from native_libs.upstream_native import prepare_native_dependencies

    native_paths = [
        Path(path).resolve(strict=True)
        for path in os.environ["JAIC_NATIVE_LIBS"].split(os.pathsep)
        if path
    ]
    if not native_paths:
        raise Failure("normal native library search path is empty")
    stdlib = Path(os.environ.get("JAIC_STDLIB", ROOT / "stdlib")).resolve(strict=True)
    STDLIB = stdlib
    if args.confine:
        # Absolute: the default lookup goes through `crates/jaic/..`, which a sandbox does not mount.
        os.environ["JAIC_STDLIB"] = str(stdlib)
    preparation = prepare_native_dependencies(
        args.platform, native_paths[0], stdlib, ROOT
    )
    (shots.parent / "upstream-native-preparation.json").write_text(
        json.dumps(preparation, indent=2) + "\n", encoding="utf-8"
    )
    args.runtime_dirs = []
    if WINDOWS:
        # Folders the programs load DLLs from, which their sandbox must be able to read.
        args.runtime_dirs = [Path(preparation["runtime_dir"]), native_paths[0]]
        # Linked crash consumers run in per-project scratch directories. Windows
        # needs the source-built provider on ordinary PATH, independent of Mesa.
        os.environ["PATH"] = os.pathsep.join(
            [
                preparation["runtime_dir"],
                str(native_paths[0]),
                os.environ.get("PATH", ""),
            ]
        )
    results = []
    step_records = {}
    for check in checks:
        decision = unavailable_decision(check, args.platform)
        print(f"== {check['id']}", flush=True)
        if decision:
            status, reason = decision
            print(f"    {status.upper()} {reason}")
            results.append((check["id"], status, reason))
            continue
        try:
            rows = run_check(check, args, args.platform, shots) or []
            step_records[check["id"]] = rows
            unavailable = [
                r["reason"] for r in rows if r["status"] == "platform_unavailable"
            ]
            if unavailable:
                results.append(
                    (check["id"], "platform_unavailable", "; ".join(unavailable))
                )
            else:
                results.append((check["id"], *judge(check, args.platform, None)))
        except Failure as e:
            print(f"    FAIL {e}")
            results.append((check["id"], *judge(check, args.platform, str(e))))
        except Exception as e:  # noqa: BLE001 - a broken check must not hide the others
            print(f"    ERROR {type(e).__name__}: {e}")
            results.append(
                (check["id"], *judge(check, args.platform, f"{type(e).__name__}: {e}"))
            )
    print(f"\n{args.platform}:")
    for id_, status, note in results:
        print(f"  {status:5} {id_}" + (f"  {note}" if note else ""))
    counts = {
        status: sum(s == status for _, s, _ in results)
        for status in (
            "pass",
            "FAIL",
            "xfail",
            "XPASS",
            "skip",
            "platform_unavailable",
            "disabled",
        )
    }
    print("  " + ", ".join(f"{count} {status}" for status, count in counts.items()))
    if args.report:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(
            json.dumps(
                {
                    "schema": 1,
                    "platform": args.platform,
                    "selected_cases": len(checks),
                    "counts": counts,
                    "results": [
                        {
                            "id": id_,
                            "status": status,
                            "passed": True
                            if status == "pass"
                            else False
                            if status in ("FAIL", "XPASS")
                            else None,
                            "reason": note or None,
                            "steps": step_records.get(id_, []),
                        }
                        for id_, status, note in results
                    ],
                },
                indent=2,
            )
            + "\n", encoding="utf-8"
        )
    return 1 if any(s in ("FAIL", "XPASS") for _, s, _ in results) else 0


if __name__ == "__main__":
    sys.exit(main())
