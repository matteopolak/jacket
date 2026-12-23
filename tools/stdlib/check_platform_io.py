#!/usr/bin/env python3
"""Original platform I/O fixtures; use an explicit source-built compiler.

Run against an integrated stdlib using --stdlib. On Windows --native exercises
actual OS behavior. Cross source checks never count as Windows execution.
"""

import argparse
import atexit
import json
import os
import platform
import re
import shutil
from pathlib import Path
import subprocess
import sys
import time

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.process import run as toolkit_run
from toolkit.repo import ROOT, cargo_target_dir
from repo_output import output_dir
from toolkit.cli import add_jaic_argument, utf8_output
from stdlib.jacket_tests import jacket_binary
from toolkit.hashing import sha256_bytes


# The platform programs this driver builds for Windows and runs through the Wasm checks, as
# paths below stdlib/ without the extension.
CONTRACTS = (
    "File/tests/unicode-paths",
    "Process/tests/lifecycle",
    "Runtime_Support/tests/binary-output",
    "Runtime_Support/tests/startup-arguments",
    "Runtime_Support_Crash_Handler/tests/windows-records",
    "Thread/tests/synchronization",
    "Thread/tests/thread-group",
)


def wasm_skip_reason(jacket, source, env):
    """Why `jacket test` skips the contract at `source` on Wasm, or None when it runs there.

    `--check-only` decides the skips without a Wasm runner, so for a test that does not skip it also type-checks it;
    a failure there is left for the Wasm modes to report.
    """
    result = toolkit_run(
        [jacket, "test", "-os", "wasm", "--check-only", "--format", "json", source.stem],
        check=False,
        capture=True,
        echo=False,
        cwd=source.parent.parent,
        env=env,
        timeout=300,
    )
    for line in result.stdout.splitlines():
        if not line.startswith("{"):
            continue
        event = json.loads(line)
        if event["type"] == "test" and event["event"] != "started" and Path(event["file"]).resolve() == source.resolve():
            return event["reason"] if event["event"] == "skipped" else None
    raise RuntimeError(f"`jacket test` reported nothing for {source}:\n{result.stdout}{result.stderr}")


def fault_failures(result, enabled, symbols=(), overflow=False):
    """Check real child results; symbols add application-frame quality coverage."""
    failed = []
    status = 0xC00000FD if overflow else 0xC0000005
    if (result.returncode & 0xFFFFFFFF) != status:
        failed.append("exception_status")
    if result.stdout:
        failed.append("unexpected_stdout")
    if not enabled:
        if result.stderr:
            failed.append("disabled_handler_stderr")
        return failed
    header = b"stack overflow" if overflow else b"Windows exception 0x00000000c0000005"
    if header not in result.stderr:
        failed.append("exception_header")
    if b"native stack:" not in result.stderr:
        failed.append("stack_header")
    frames = [line for line in result.stderr.splitlines() if line.startswith(b"  0x")]
    if len(frames) < 2:
        failed.append(f"frame_count={len(frames)}")
    # Runaway recursion is far deeper than the 64 frames the handler prints, so an overflow's
    # stack is truncated by design; any other fault must unwind completely.
    for text in [
        b"unwind failed",
        b"invalid native stack",
        b"no progress",
        b"stack unavailable",
        *([] if overflow else [b"stack truncated"]),
    ]:
        if text in result.stderr:
            failed.append(text.decode())
    for symbol in symbols:
        if not any(
            len(line.split()) >= 2 and line.split()[1] == symbol.encode()
            for line in frames
        ):
            failed.append("missing_symbol=" + symbol)
    return failed


def windows_symbol_run(command, cwd, env, save):
    """Run `command` from `cwd` and keep what it printed in `save`."""
    result = subprocess.run(command, cwd=cwd, env=env, capture_output=True, timeout=60)
    save_result(save, result)
    return result


def moved_program_failures(built, moved, library, env, symbols):
    """A crash report after the program and its PDB were moved to `moved`, run from a third folder, with the fault
    DLL and its PDB in `library`, found through `PATH`."""
    moved.mkdir(parents=True, exist_ok=True)
    for name in ["startup-crash.exe", "startup-crash.pdb", "platform_io_windows_crash.dll"]:
        shutil.copy2(built / name, moved / name)
    elsewhere = moved / "elsewhere"
    elsewhere.mkdir(exist_ok=True)
    result = windows_symbol_run(
        [str(moved / "startup-crash.exe")],
        elsewhere,
        {**env, "PATH": str(library) + os.pathsep + env.get("PATH", "")},
        moved / "actual-result",
    )
    failed = fault_failures(result, True, symbols)
    return failed and f"{failed}; {result}"


def debug_symbol_failures(output, library, env):
    """The Debug helper's names for frames of the program and of a DLL it loads from another folder."""
    debug = ROOT / "stdlib/Debug"
    program = output / "windows-symbols/debug/debug-windows-symbols.exe"
    program.parent.mkdir(parents=True, exist_ok=True)
    built = subprocess.run(
        [
            "clang", "-std=c11", "-O2", "-g", "-fno-omit-frame-pointer", "-Wall", "-Wextra", "-Werror", "-I", str(debug / "debug-native"),
            str(debug / "tests/driven/debug-windows-symbols.c"), str(debug / "debug-native/runtime-windows.c"),
            "-ldbghelp", "-ladvapi32", "-luser32",
            "-Wl,/PDBALTPATH:%_PDB%", "-o", str(program),
        ],
        cwd=ROOT,
        env=env,
    )
    if built.returncode:
        return "the program did not build"
    elsewhere = program.parent / "elsewhere"
    elsewhere.mkdir(exist_ok=True)
    result = windows_symbol_run(
        [str(program), str(library / "platform_io_fault_sdk.dll")],
        elsewhere,
        env,
        program.parent / "actual-result",
    )
    missing = [name for name in ["sdk_call_leaf", "report", "main"] if name.encode() + b"+0x" not in result.stdout]
    return (result.returncode or missing) and f"missing {missing}; {result}"


def nullguard_failures(result):
    """O0 Jai near-null safety is separate from hardware-exception handling."""
    failed = []
    if result.returncode != 1:
        failed.append("nullguard_status")
    if result.stdout:
        failed.append("unexpected_stdout")
    expected = (
        rb"(?:.*[/])?windows-nullguard\.jai:[0-9]+: error: null pointer dereference: "
        rb"write at address 0x1, just past null \(a member of a null struct pointer\?\)\n"
    )
    if re.fullmatch(expected, result.stderr.replace(b"\\", b"/")) is None:
        failed.append("nullguard_diagnostic")
    return failed


UNICODE_SYMBOL = "unicode_fault_\u2500_\u00e9"


def console_stderr_text(command, env):
    """Runs `command` with stderr on a fresh console screen buffer at code page 437 and returns
    the buffer's cells as text, one line per row."""
    import ctypes
    import msvcrt
    from ctypes import wintypes

    class Coord(ctypes.Structure):
        _fields_ = [("x", ctypes.c_short), ("y", ctypes.c_short)]

    class Attributes(ctypes.Structure):
        _fields_ = [
            ("length", wintypes.DWORD),
            ("descriptor", ctypes.c_void_p),
            ("inherit", wintypes.BOOL),
        ]

    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel32.CreateConsoleScreenBuffer.restype = wintypes.HANDLE
    kernel32.CreateConsoleScreenBuffer.argtypes = [
        wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD, ctypes.c_void_p,
    ]
    kernel32.SetConsoleScreenBufferSize.argtypes = [wintypes.HANDLE, Coord]
    kernel32.ReadConsoleOutputCharacterW.argtypes = [
        wintypes.HANDLE, ctypes.c_wchar_p, wintypes.DWORD, Coord, ctypes.POINTER(wintypes.DWORD),
    ]
    kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    width, height = 240, 300
    # Fails when this process already has a console, which then serves as well.
    kernel32.AllocConsole()
    page = kernel32.GetConsoleOutputCP()
    if not kernel32.SetConsoleOutputCP(437):
        raise OSError(ctypes.get_last_error(), "SetConsoleOutputCP")
    attributes = Attributes(ctypes.sizeof(Attributes), None, True)
    buffer = kernel32.CreateConsoleScreenBuffer(0xC0000000, 3, ctypes.byref(attributes), 1, None)
    if not buffer or buffer == wintypes.HANDLE(-1).value:
        raise OSError(ctypes.get_last_error(), "CreateConsoleScreenBuffer")
    descriptor = None
    try:
        if not kernel32.SetConsoleScreenBufferSize(buffer, Coord(width, height)):
            raise OSError(ctypes.get_last_error(), "SetConsoleScreenBufferSize")
        descriptor = msvcrt.open_osfhandle(buffer, 0)
        subprocess.run(
            command, cwd=ROOT, env=env, stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL, stderr=descriptor, timeout=60,
        )
        cells = ctypes.create_unicode_buffer(width * height)
        read = wintypes.DWORD()
        if not kernel32.ReadConsoleOutputCharacterW(buffer, cells, width * height, Coord(0, 0), ctypes.byref(read)):
            raise OSError(ctypes.get_last_error(), "ReadConsoleOutputCharacterW")
        text = cells[: read.value]
        return "\n".join(text[i : i + width].rstrip() for i in range(0, len(text), width)).rstrip()
    finally:
        # Closing the descriptor closes the buffer handle it owns.
        if descriptor is None:
            kernel32.CloseHandle(buffer)
        else:
            os.close(descriptor)
        kernel32.SetConsoleOutputCP(page)


def unicode_fault_failures(command, env):
    """The crash provider's stack names `unicode_fault_─_é`: a pipe must get its exact UTF-8
    bytes and a code page 437 console the characters."""
    failed = []
    piped = subprocess.run(command, cwd=ROOT, env=env, capture_output=True, timeout=60)
    if piped.returncode == 0:
        failed.append("pipe_run_did_not_fault")
    if UNICODE_SYMBOL.encode() not in piped.stderr:
        failed.append("pipe_missing_symbol")
    shown = console_stderr_text(command, env)
    if UNICODE_SYMBOL not in shown:
        failed.append("console_missing_symbol")
    return failed, piped.stderr, shown


def place_file(source, destination):
    """Copy `source` to `destination`, unless `jaic` already put the same file there.

    The compiler links a native library's DLL next to the program it builds, so copying the
    source over that link is a sharing violation on Windows.
    """
    if destination.exists() and destination.samefile(source):
        return
    shutil.copy2(source, destination)


def save_result(directory, result, failed=()):
    """Only original own-fixture output; no environment, auth, or vendor logs."""
    directory.mkdir(parents=True, exist_ok=True)
    (directory / "stdout.bin").write_bytes(result.stdout)
    (directory / "stderr.bin").write_bytes(result.stderr)
    (directory / "result.json").write_text(
        json.dumps(
            {
                "command": list(map(str, result.args)),
                "returncode": result.returncode,
                "status_u32": result.returncode & 0xFFFFFFFF,
                "failed": list(failed),
                "stdout_repr": repr(result.stdout),
                "stderr_repr": repr(result.stderr),
            },
            indent=2,
        )
        + "\n", encoding="utf-8"
    )


def run(command, env, expected=None, expected_stderr=b"", failure_directory=None):
    result = toolkit_run(
        command,
        check=False,
        capture=True,
        echo=False,
        text=False,
        cwd=ROOT,
        env=env,
        timeout=60,
    )
    if (
        result.returncode
        or result.stderr.replace(b"\\", b"/") != expected_stderr
        or (expected is not None and result.stdout != expected.encode())
    ):
        key = sha256_bytes(repr(list(map(str, command))).encode())[:16]
        save_result(
            (failure_directory or output_dir("platform-io-tests", "failures")) / key,
            result,
            [f"expected_stdout={expected!r}", f"expected_stderr={expected_stderr!r}"],
        )
        raise RuntimeError(
            f"{' '.join(map(str, command))}\nexit={result.returncode}\n"
            f"stdout={result.stdout!r}\nstderr={result.stderr!r}\n"
            f"expected_stdout={expected!r}; expected_stderr={expected_stderr!r}; own_result={key}"
        )


def expect_diagnostic(command, env, message):
    result = toolkit_run(
        command,
        check=False,
        capture=True,
        echo=False,
        text=False,
        cwd=ROOT,
        env=env,
        timeout=60,
    )
    if result.returncode == 0 or message.encode() not in result.stdout + result.stderr:
        raise RuntimeError(f"missing required diagnostic {message!r}: {result}")


def run_wasm_contract(compiler, source, output, env, attempt, reason):
    """Return explicit per-mode results; unavailable is never a successful run. `reason` is what `wasm_skip_reason`
    said of `source`."""
    modes = ["wasm-check", "wasm-interp", "wasm-native-O0", "wasm-native-O2"]
    if reason:
        return [
            {
                "case": source.stem,
                "mode": mode,
                "status": "platform_unavailable",
                "passed": None,
                "reason": reason,
            }
            for mode in modes
        ]
    results = [
        attempt([compiler, source, "-check", "-no_dce", "-os", "wasm"], env),
        attempt([compiler, source, "-interp", "-os", "wasm"], env, "ok\n"),
    ]
    for optimization in ["-O0", "-O2"]:
        executable = output / (source.stem + optimization + ".wasm")
        built = attempt(
            [compiler, source, "-os", "wasm", optimization, "-exe", executable], env
        )
        results.append(
            built
            and attempt(
                ["node", "--no-warnings", ROOT / "tools/wasi_run.ts", executable],
                env,
                "ok\n",
            )
        )
    return [
        {
            "case": source.stem,
            "mode": mode,
            "status": "passed" if passed else "failed",
            "passed": passed,
            "reason": None,
        }
        for mode, passed in zip(modes, results)
    ]


def main():
    utf8_output()  # the fault tests print the Unicode text a program wrote to the console
    parser = argparse.ArgumentParser(description=__doc__)
    add_jaic_argument(parser, required=True)
    parser.add_argument("--stdlib", type=Path, required=True)
    parser.add_argument(
        "--compiler-build-root",
        type=Path,
        default=cargo_target_dir(),
        help="directory containing the explicitly source-built compiler",
    )
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=output_dir("platform-io-tests"),
        help="owned artifact/capture directory; defaults to checkout target",
    )
    parser.add_argument("--native", action="store_true")
    parser.add_argument("--cross-check", action="store_true")
    parser.add_argument(
        "--wasm",
        action="store_true",
        help="execute Wasm interpreter and real WASI O0/O2",
    )
    parser.add_argument(
        "--case",
        action="append",
        choices=CONTRACTS,
        help="select contract cases; omitted means all cases, argument bridge always runs",
    )
    parser.add_argument(
        "--windows-build",
        choices=["x64", "arm64"],
        help="cross-build Windows fixtures; requires the selected native toolchain",
    )
    parser.add_argument(
        "--windows-process",
        action="store_true",
        help="check and run the public Windows Process ownership/capture suite",
    )
    parser.add_argument(
        "--windows-crash",
        action="store_true",
        help="source-build Windows exception diagnostics and the enabled-startup fault fixture",
    )
    args = parser.parse_args()
    failures = []
    wasm_results = []
    output = args.output_dir.resolve()
    output.mkdir(parents=True, exist_ok=True)

    def attempt(command, env, expected=None, expected_stderr=b""):
        try:
            run(command, env, expected, expected_stderr, output / "failures")
            return True
        except (RuntimeError, OSError, subprocess.SubprocessError) as error:
            failures.append(str(error))
            print("FAILED", error, file=sys.stderr, flush=True)
            return False

    def diagnostic(command, env, message):
        try:
            expect_diagnostic(command, env, message)
            return True
        except (RuntimeError, OSError, subprocess.SubprocessError) as error:
            failures.append(str(error))
            print("FAILED", error, file=sys.stderr, flush=True)
            return False

    def report(before, *label):
        print("passed" if len(failures) == before else "FAILED", *label, flush=True)

    compiler = args.jaic.resolve(strict=True)
    if not compiler.is_relative_to(args.compiler_build_root.resolve(strict=True)):
        parser.error("use the compiler source-built under --compiler-build-root")
    env = dict(os.environ, JAIC_STDLIB=str(args.stdlib.resolve(strict=True)))
    jacket = jacket_binary(compiler) if args.wasm else None
    conflict = (
        ROOT
        / "stdlib/Runtime_Support/tests/negative/windows-configuration-conflict.jai"
    )
    for cpu in ["x64", "arm64"]:
        rejected = subprocess.run(
            [str(compiler), str(conflict), "-os", "windows", "-cpu", cpu, "-check"],
            cwd=ROOT,
            env=env,
            capture_output=True,
            timeout=60,
        )
        if (
            rejected.returncode != 1
            or b"conflicts with the configured runtime instance" not in rejected.stderr
            or rejected.stdout
        ):
            raise RuntimeError(
                f"expected original runtime configuration conflict: {rejected}"
            )
    # Portable control-flow unit test only; SDK/native fixtures below prove OS behavior.
    if args.windows_crash:
        iterator_exe = output / (
            "stack-iteration" + (".exe" if os.name == "nt" else "")
        )
        if attempt(
            [
                "clang",
                "-std=c11",
                "-O2",
                "-Wall",
                "-Wextra",
                "-Werror",
                ROOT
                / "stdlib/Runtime_Support_Crash_Handler/tests/native/stack-iteration.c",
                "-o",
                iterator_exe,
            ],
            env,
        ):
            attempt([iterator_exe], env, "")
    cpu = args.windows_build or (
        "arm64"
        if platform.machine().lower() in {"arm64", "aarch64"} and os.name == "nt"
        else "x64"
    )
    fault_sdk_dll = output / "platform_io_fault_sdk.dll"
    if args.windows_crash:
        # Test-only hardware fault source, compiled independently of Jai guards.
        fault_sdk_library = output / (
            "platform_io_fault_sdk.lib"
            if os.name == "nt"
            else "libplatform_io_fault_sdk.dll.a"
        )
        fault_sdk_dll.unlink(missing_ok=True)
        fault_sdk_library.unlink(missing_ok=True)
        if os.name == "nt":
            fault_compiler = "clang"
            triple = "aarch64" if cpu == "arm64" else "x86_64"
            fault_target = [f"--target={triple}-pc-windows-msvc"]
            # A PDB named without its folder, as `jaic` names a program's.
            fault_linker = [f"-Wl,/IMPLIB:{fault_sdk_library}", "-Wl,/PDBALTPATH:%_PDB%"]
        else:
            triple = "aarch64" if cpu == "arm64" else "x86_64"
            fault_compiler = (
                shutil.which(triple + "-w64-mingw32-clang")
                or triple + "-w64-mingw32-gcc"
            )
            fault_target = []
            fault_linker = [f"-Wl,--out-implib,{fault_sdk_library}"]
        attempt(
            [
                fault_compiler,
                *fault_target,
                "-std=c11",
                "-shared",
                "-O2",
                "-g",
                # The Debug helper's stack capture follows frame pointers.
                "-fno-omit-frame-pointer",
                "-Wall",
                "-Wextra",
                "-Werror",
                ROOT
                / "stdlib/Runtime_Support_Crash_Handler/tests/native/windows-fault-sdk.c",
                "-o",
                fault_sdk_dll,
                *fault_linker,
            ],
            env,
        )
    if os.name == "nt" or args.windows_build or args.windows_crash:
        # The checks link the DLL's import library, which this build writes under the name of the
        # static archive that programs link. Put the archive back when the run ends: left as the import
        # library, every program built later needs the DLL beside it to start (0xC0000135).
        archive = (
            args.stdlib.resolve()
            / "internal/runtime/crash-native/platform_io_windows_crash.lib"
        )
        if os.name == "nt" and archive.exists():
            kept = archive.read_bytes()
            atexit.register(archive.write_bytes, kept)
        subprocess.run(
            [
                sys.executable,
                str(ROOT / "tools/stdlib/build_platform_io_runtime.py"),
                "--stdlib",
                str(args.stdlib.resolve()),
                "--cpu",
                cpu,
                "--import-library",
            ],
            cwd=ROOT,
            check=True,
        )
        place_file(
            args.stdlib.resolve()
            / "internal/runtime/crash-native/platform_io_windows_crash.dll",
            output / "platform_io_windows_crash.dll",
        )
    if os.name == "nt" or args.windows_build or args.windows_crash:
        # This SDK check supplies real host-image probes for the test only.
        # It neither replaces nor links into the production crash backend.
        sdk_dll = output / "platform_io_section_sdk.dll"
        sdk_library = output / (
            "platform_io_section_sdk.lib"
            if os.name == "nt"
            else "libplatform_io_section_sdk.dll.a"
        )
        sdk_dll.unlink(missing_ok=True)
        sdk_library.unlink(missing_ok=True)
        if os.name == "nt":
            c_compiler = "clang"
            c_target = [
                f"--target={'aarch64' if cpu == 'arm64' else 'x86_64'}-pc-windows-msvc"
            ]
            c_linker = [f"-Wl,/IMPLIB:{sdk_library}"]
        else:
            c_compiler = (
                shutil.which(
                    f"{'aarch64' if cpu == 'arm64' else 'x86_64'}-w64-mingw32-clang"
                )
                or f"{'aarch64' if cpu == 'arm64' else 'x86_64'}-w64-mingw32-gcc"
            )
            c_target = []
            c_linker = [f"-Wl,--out-implib,{sdk_library}"]
        attempt(
            [
                c_compiler,
                *c_target,
                "-std=c11",
                "-shared",
                "-O2",
                "-Wall",
                "-Wextra",
                "-Werror",
                ROOT
                / "stdlib/Runtime_Support_Crash_Handler/tests/native/windows-section-sdk.c",
                "-o",
                sdk_dll,
                *c_linker,
                "-ldbghelp",
            ],
            env,
        )
    helper = output / "process-helper.exe"
    if os.name == "nt":
        helper.unlink(missing_ok=True)
        attempt(
            [
                compiler,
                ROOT / "stdlib/Process/tests/driven/windows-process-child.jai",
                "-O2",
                "-exe",
                helper,
            ],
            env,
        )
    fixtures = [
        ROOT / "stdlib" / f"{case}.jai"
        for case in CONTRACTS
        if not args.case or case in args.case
    ]
    for source in fixtures:
        before = len(failures)
        if args.cross_check:
            for system, target_cpu in [
                ("windows", "x64"),
                ("windows", "arm64"),
                ("macos", "arm64"),
                ("linux", "x64"),
            ]:
                attempt(
                    [
                        compiler,
                        source,
                        "-check",
                        "-no_dce",
                        "-os",
                        system,
                        "-cpu",
                        target_cpu,
                    ],
                    env,
                )
        fixture_args = (
            [helper] if os.name == "nt" and source.stem == "lifecycle" else []
        )
        if not fixture_args:
            # Exercise ordinary CLI startup as well as the explicit argv form.
            # Always supplying -- hid the Windows zero-vector SDK hook failure.
            attempt([compiler, source, "-interp"], env, "ok\n")
        attempt([compiler, source, "-interp", "--", *fixture_args], env, "ok\n")
        if args.native:
            for optimization in ["-O0", "-O2"]:
                executable = output / (
                    source.stem + optimization + (".exe" if os.name == "nt" else "")
                )
                if attempt([compiler, source, optimization, "-exe", executable], env):
                    attempt([executable, *fixture_args], env, "ok\n")
        if args.wasm:
            reason = wasm_skip_reason(jacket, source, env)
            rows = run_wasm_contract(compiler, source, output, env, attempt, reason)
            wasm_results.extend(rows)
            for row in rows:
                print(
                    row["status"],
                    source.stem,
                    row["mode"],
                    row["reason"] or "",
                    flush=True,
                )
        report(before, "required checks", source.relative_to(ROOT))
    source = ROOT / "stdlib/Thread/tests/driven/windows-noassert.jai"
    before = len(failures)
    if args.cross_check or os.name == "nt" or args.windows_build:
        for target_cpu in ["x64", "arm64"]:
            attempt(
                [
                    compiler,
                    source,
                    "-os",
                    "windows",
                    "-cpu",
                    target_cpu,
                    "-check",
                    "-no_dce",
                ],
                env,
            )
    if os.name == "nt":
        attempt([compiler, source, "-interp"], env, "ok\n")
        attempt([compiler, source, "-interp", "--"], env, "ok\n")
        if args.native:
            for optimization in ["-O0", "-O2"]:
                executable = output / (source.stem + optimization + ".exe")
                if attempt([compiler, source, optimization, "-exe", executable], env):
                    attempt([executable], env, "ok\n")
    elif args.windows_build:
        for optimization in ["-O0", "-O2"]:
            attempt(
                [
                    compiler,
                    source,
                    "-os",
                    "windows",
                    "-cpu",
                    args.windows_build,
                    optimization,
                    "-exe",
                    output / (source.stem + optimization + ".exe"),
                ],
                env,
            )
    report(
        before,
        "Windows Thread lifecycle, caller assertions disabled",
        source.relative_to(ROOT),
    )
    source = ROOT / "stdlib/Runtime_Support/tests/command-line-arguments.jai"
    arguments = ["雪😀", "", 'quote" and slash\\']
    before = len(failures)
    attempt([compiler, source, "-interp", "--", *arguments], env, "ok\n")
    if args.native:
        for optimization in ["-O0", "-O2"]:
            executable = output / (
                "arguments" + optimization + (".exe" if os.name == "nt" else "")
            )
            if attempt([compiler, source, optimization, "-exe", executable], env):
                attempt([executable, *arguments], env, "ok\n")
    report(before, source.relative_to(ROOT))
    if args.windows_build:
        for source in [
            *fixtures,
            ROOT / "stdlib/Runtime_Support/tests/command-line-arguments.jai",
        ]:
            before = len(failures)
            for optimization in ["-O0", "-O2"]:
                executable = output / (
                    source.stem
                    + "-windows-"
                    + args.windows_build
                    + optimization
                    + ".exe"
                )
                attempt(
                    [
                        compiler,
                        source,
                        "-os",
                        "windows",
                        "-cpu",
                        args.windows_build,
                        optimization,
                        "-exe",
                        executable,
                    ],
                    env,
                )
            report(before, "cross-build", source.relative_to(ROOT), args.windows_build)
    if args.windows_process:
        before = len(failures)
        source = ROOT / "stdlib/Process/tests/windows-process.jai"
        helper = ROOT / "stdlib/Process/tests/driven/windows-process-child.jai"
        for target_cpu in ["x64", "arm64"]:
            attempt(
                [
                    compiler,
                    source,
                    "-os",
                    "windows",
                    "-cpu",
                    target_cpu,
                    "-check",
                    "-no_dce",
                ],
                env,
            )
            attempt(
                [
                    compiler,
                    helper,
                    "-os",
                    "windows",
                    "-cpu",
                    target_cpu,
                    "-check",
                    "-no_dce",
                ],
                env,
            )
        if os.name == "nt" or args.windows_build:
            target = (
                []
                if os.name == "nt"
                else ["-os", "windows", "-cpu", args.windows_build]
            )
            for optimization in ["-O0", "-O2"]:
                executable = output / ("windows-process" + optimization + ".exe")
                child = output / ("windows-process-child" + optimization + ".exe")
                child_built = attempt(
                    [compiler, helper, *target, optimization, "-exe", child], env
                )
                parent_built = attempt(
                    [compiler, source, *target, optimization, "-exe", executable], env
                )
                if os.name == "nt" and child_built and parent_built:
                    attempt([executable, child], env, "ok\n")
                    for mode in ["parent-kill", "parent-keep"]:
                        marker = output / (mode + optimization + ".marker")
                        marker.unlink(missing_ok=True)
                        try:
                            if not attempt([executable, child, mode, marker], env, ""):
                                continue
                            deadline = time.monotonic() + 2
                            while time.monotonic() < deadline and not marker.exists():
                                time.sleep(0.02)
                            if marker.exists() != (mode == "parent-keep"):
                                failures.append(
                                    f"parent exit lifetime mismatch: {mode}"
                                )
                        finally:
                            marker.unlink(missing_ok=True)
        report(
            before,
            "public Windows Process",
            "native execution" if os.name == "nt" else "source/cross-build only",
        )
    if args.windows_crash:
        if os.name == "nt":
            # Native SDK lifecycle assertions execute only on an actual ARM64 OS.
            library = (
                args.stdlib.resolve()
                / "internal/runtime/crash-native/platform_io_windows_crash.lib"
            )
            for optimization in ["-O0", "-O2"]:
                executable = output / (cpu + "-crash-lifecycle" + optimization + ".exe")
                triple = "aarch64" if cpu == "arm64" else "x86_64"
                c_source = (
                    ROOT
                    / "stdlib/Runtime_Support_Crash_Handler/tests/native/windows-crash-lifecycle.c"
                )
                before = len(failures)
                if attempt(
                    [
                        "clang",
                        f"--target={triple}-pc-windows-msvc",
                        "-std=c11",
                        "-Wall",
                        "-Wextra",
                        "-Werror",
                        optimization,
                        c_source,
                        library,
                        "-ldbghelp",
                        "-o",
                        executable,
                    ],
                    env,
                ):
                    attempt([executable], env, "")
                report(before, "native SDK crash lifecycle", cpu, optimization)
                if cpu == "x64":
                    sdk_exe = output / ("x64-stackwalk-sdk" + optimization + ".exe")
                    if attempt(
                        [
                            "clang",
                            "--target=x86_64-pc-windows-msvc",
                            "-std=c11",
                            "-Wall",
                            "-Wextra",
                            "-Werror",
                            optimization,
                            ROOT
                            / "stdlib/Runtime_Support_Crash_Handler/tests/native/windows-x64-stackwalk-sdk.c",
                            "-ldbghelp",
                            "-o",
                            sdk_exe,
                        ],
                        env,
                    ):
                        try:
                            result = subprocess.run(
                                [str(sdk_exe)],
                                cwd=ROOT,
                                env=env,
                                capture_output=True,
                                timeout=60,
                            )
                        except (OSError, subprocess.SubprocessError) as error:
                            failures.append(
                                f"native SDK walk execution failed: {error}"
                            )
                            print("FAILED", failures[-1], file=sys.stderr, flush=True)
                            continue
                        save_result(output / ("sdk-walk" + optimization), result)
                        print(
                            "native SDK walk",
                            optimization,
                            repr(result.stdout),
                            repr(result.stderr),
                            flush=True,
                        )
                        if result.returncode or result.stderr:
                            failures.append(f"native SDK walk failed: {result}")
        bootstrap = ROOT / "stdlib/Runtime_Support/tests/windows-crash-bootstrap.jai"
        for target_cpu in ["x64", "arm64"]:
            attempt(
                [
                    compiler,
                    bootstrap,
                    "-os",
                    "windows",
                    "-cpu",
                    target_cpu,
                    "-check",
                    "-no_dce",
                ],
                env,
            )
        if os.name == "nt" and args.windows_crash:
            library = output / "windows-symbols/debug/library"
            library.mkdir(parents=True, exist_ok=True)
            for name in [fault_sdk_dll.name, fault_sdk_dll.with_suffix(".pdb").name]:
                shutil.copy2(output / name, library / name)
            named = debug_symbol_failures(output, library, env)
            if named:
                failures.append(f"Windows Debug helper symbols: {named}")
                print("FAILED", failures[-1], file=sys.stderr, flush=True)
            else:
                print("passed Windows Debug helper symbols of a DLL elsewhere", flush=True)
        for optimized in [False, True]:
            for policy in ["off", "on", "default"]:
                children = [
                    "Runtime_Support/tests/startup-arguments",
                    "Runtime_Support_Crash_Handler/tests/driven/windows-fault",
                    "Runtime_Support_Crash_Handler/tests/driven/windows-symbol-fault",
                    "Runtime_Support_Crash_Handler/tests/driven/windows-null-call-fault",
                    "Runtime_Support_Crash_Handler/tests/driven/windows-stack-overflow",
                    "Runtime_Support_Crash_Handler/tests/driven/windows-unicode-fault",
                ]
                if not optimized:
                    children.append(
                        "Runtime_Support_Crash_Handler/tests/driven/windows-nullguard"
                    )
                for child_name in children:
                    enabled = policy != "off"
                    builder = (
                        ROOT
                        / "stdlib/Runtime_Support/tests/driven"
                        / (
                            "windows-default-startup-build.jai"
                            if policy == "default"
                            else "windows-startup-build.jai"
                        )
                    )
                    label = f"{cpu}-O{2 if optimized else 0}-{policy}-{child_name.rsplit('/', 1)[1]}"
                    crash_output = output / "windows-crash" / label
                    crash_output.mkdir(parents=True, exist_ok=True)
                    definitions = (
                        f"OPTIMIZED :: {str(optimized).lower()}; BACKTRACE_ENABLED :: {str(enabled).lower()}; "
                        f'OUTPUT_PATH :: "{crash_output.as_posix()}"; '
                        f'CHILD_SOURCE :: "{(ROOT / "stdlib" / (child_name + ".jai")).as_posix()}";'
                    )
                    command = [
                        compiler,
                        builder,
                        "-os",
                        "windows",
                        "-cpu",
                        cpu,
                        "-add",
                        definitions,
                        "-exe",
                        crash_output / "builder.exe",
                    ]
                    if args.cross_check:
                        other_cpu = "arm64" if cpu == "x64" else "x64"
                        workspace = (
                            "default Windows startup"
                            if policy == "default"
                            else "Windows entry contract"
                        )
                        # The CLI deliberately warns that a checked metaprogram's
                        # child executable is unwritten. Require exactly that
                        # diagnostic; every other warning/error still fails.
                        expected_warning = (
                            f"warning: `jaic -check` does not write {crash_output.relative_to(ROOT).as_posix()}/startup-crash "
                            f"(workspace `{workspace}` asks for an executable)\n"
                            f"help: `jaic {builder.as_posix()}` (or `jaic {builder.as_posix()} -interp`) writes it\n"
                        ).encode()
                        attempt(
                            [
                                compiler,
                                builder,
                                "-os",
                                "windows",
                                "-cpu",
                                other_cpu,
                                "-check",
                                "-no_dce",
                                "-add",
                                definitions,
                            ],
                            env,
                            "",
                            expected_warning,
                        )
                    if not attempt(command, env):
                        continue
                    if enabled:
                        place_file(
                            args.stdlib.resolve()
                            / "internal/runtime/crash-native/platform_io_windows_crash.dll",
                            crash_output / "platform_io_windows_crash.dll",
                        )
                    if child_name.endswith(("windows-fault", "windows-symbol-fault", "windows-unicode-fault")):
                        place_file(fault_sdk_dll, crash_output / fault_sdk_dll.name)
                        if os.name == "nt":
                            # The compiler links the DLL there; its PDB goes with it.
                            shutil.copy2(fault_sdk_dll.with_suffix(".pdb"), crash_output)
                    if os.name == "nt":
                        if child_name.endswith("startup-arguments"):
                            before = len(failures)
                            attempt([crash_output / "startup-crash.exe"], env, "ok\n")
                            report(before, "native Windows startup option", label)
                            continue
                        if child_name.endswith("windows-unicode-fault"):
                            # With the provider off nothing names the frame.
                            if not enabled:
                                continue
                            try:
                                failed, piped, shown = unicode_fault_failures(
                                    [str(crash_output / "startup-crash.exe")], env
                                )
                            except (OSError, subprocess.SubprocessError) as error:
                                failed, piped, shown = [f"execution: {error}"], b"", ""
                            print("unicode fault", label, "pipe:", repr(piped), flush=True)
                            print("unicode fault", label, "console:", shown, sep="\n", flush=True)
                            if failed:
                                failures.append(f"Windows non-ASCII crash output ({label}): {failed}")
                                print("FAILED", failures[-1], file=sys.stderr, flush=True)
                            else:
                                print("passed Windows non-ASCII crash output", label, flush=True)
                            continue
                        try:
                            result = subprocess.run(
                                [str(crash_output / "startup-crash.exe")],
                                cwd=ROOT,
                                env=env,
                                capture_output=True,
                                timeout=60,
                            )
                        except (OSError, subprocess.SubprocessError) as error:
                            failures.append(
                                f"Windows fault execution failed ({label}): {error}"
                            )
                            print("FAILED", failures[-1], file=sys.stderr, flush=True)
                            continue
                        symbols = {
                            "windows-symbol-fault": ("fault_leaf", "fault_middle", "sdk_fault_leaf"),
                            "windows-null-call-fault": ("null_call_leaf", "null_call_middle"),
                        }.get(child_name.rsplit("/", 1)[1], ())
                        failed = (
                            nullguard_failures(result)
                            if child_name.endswith("windows-nullguard")
                            else fault_failures(
                                result,
                                enabled,
                                symbols,
                                child_name.endswith("windows-stack-overflow"),
                            )
                        )
                        save_result(crash_output / "actual-result", result, failed)
                        if enabled and child_name.endswith("windows-symbol-fault"):
                            library = output / "windows-symbols" / label / "library"
                            library.mkdir(parents=True, exist_ok=True)
                            for name in [fault_sdk_dll.name, fault_sdk_dll.with_suffix(".pdb").name]:
                                shutil.copy2(output / name, library / name)
                            moved = moved_program_failures(
                                crash_output, library.parent / "moved", library, env, symbols
                            )
                            if moved:
                                failures.append(f"Windows symbols of a moved program ({label}): {moved}")
                                print("FAILED", failures[-1], file=sys.stderr, flush=True)
                            else:
                                print("passed Windows symbols of a moved program", label, flush=True)
                        if failed:
                            failures.append(
                                f"Windows exception diagnostic mismatch ({label}): {failed}; {result}"
                            )
                            print(
                                "FAILED native Windows exception option",
                                label,
                                file=sys.stderr,
                                flush=True,
                            )
                        else:
                            print(
                                "passed native Windows exception option",
                                label,
                                flush=True,
                            )
                    else:
                        print(
                            "cross-built Windows exception option; native execution outstanding",
                            label,
                            flush=True,
                        )
    (output / "wasm-results.json").write_text(
        json.dumps({"results": wasm_results}, indent=2) + "\n", encoding="utf-8"
    )
    if failures:
        raise RuntimeError(
            f"{len(failures)} platform I/O checks failed; all independent checks above were retained\n"
            + "\n".join(failures)
        )


if __name__ == "__main__":
    main()
