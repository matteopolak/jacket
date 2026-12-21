"""The Windows sandbox: an AppContainer with no capabilities, plus the folder grants a run needs.

An AppContainer is a token with a package SID and no capabilities. It has no network (no
`internetClient` capability, and loopback is blocked unless exempted), cannot read the user's profile or
other files, and can read only what its SID or `ALL APPLICATION PACKAGES` is granted: the Windows folder
and Program Files already are. The harness grants the container SID read access to the compilers' installs,
the stdlib and the workload copies, and modify access to the run's scratch folder, with `icacls`, and takes
the grants away when the sandbox closes.

A program that loads user32 (most do) also needs to open the session's window station and desktop. An
interactive desktop admits AppContainers; the window station of a service session, such as an ssh login,
does not, and the program dies at start with STATUS_DLL_INIT_FAILED. The container SID is granted read
access to both for its lifetime.

A container cannot find Visual Studio: the setup instance records under ProgramData admit everyone
except AppContainers, and only an administrator could change that. The harness finds the installation
outside the container and hands runs the environment of a developer prompt (`developer_prompt`), which
jaic reads in place of the search.

Everything OS-specific is a few `ctypes` calls (`winapi.py`); the `icacls` command lines are
plain text builders that the tests check on any OS.
"""
from __future__ import annotations

import atexit
import ctypes
import functools
import os
import shutil
import subprocess
import sys
import uuid
from pathlib import Path

from bench import winapi
from bench.winapi import api


class ContainerError(RuntimeError):
    pass


def new_container_name() -> str:
    """A profile name for one run: AppContainer names allow letters, digits, dots, dashes and underscores."""
    return f'jacket.bench.{uuid.uuid4().hex[:16]}'


def grant_command(path: Path, sid: str, write: bool) -> list[str]:
    """`icacls` arguments that give the container read (or modify) access to `path`; a folder's grant is
    inherited by what is inside it, now and later."""
    rights = 'M' if write else 'RX'
    flags = '(OI)(CI)' if path.is_dir() else ''
    return ['icacls', str(path), '/grant', f'*{sid}:{flags}({rights})']


def revoke_command(path: Path, sid: str) -> list[str]:
    return ['icacls', str(path), '/remove:g', f'*{sid}']


def loopback_command(sid: str, allow: bool) -> list[str]:
    """`CheckNetIsolation` arguments that let (or stop letting) the container use the loopback interface.
    Adding the exemption needs an elevated prompt."""
    return ['CheckNetIsolation', 'LoopbackExempt', '-a' if allow else '-d', f'-p={sid}']


# What user32 needs to start: enumerate and read the window station and its global atoms, and read the
# desktop's objects.
WINSTA_RIGHTS = 0x0001 | 0x0002 | 0x0020 | 0x0100 | 0x20000  # ENUMDESKTOPS, READATTRIBUTES, ACCESSGLOBALATOMS, ENUMERATE, READ_CONTROL
DESKTOP_RIGHTS = 0x0001 | 0x0040 | 0x20000  # READOBJECTS, ENUMERATE, READ_CONTROL


def window_objects() -> list[tuple[object, int]]:
    """This process's window station and its thread's desktop, with the rights a container needs on each."""
    calls = api()
    return [(calls.GetProcessWindowStation(), WINSTA_RIGHTS),
            (calls.GetThreadDesktop(calls.GetCurrentThreadId()), DESKTOP_RIGHTS)]


def reject_broad(path: Path) -> None:
    """A grant on a drive root or the home folder would undo the sandbox."""
    resolved = path.resolve()
    if resolved == Path(resolved.anchor) or resolved == Path.home().resolve():
        raise ContainerError(f'refusing to grant the container access to {resolved}')


class AppContainer:
    """One AppContainer profile and its grants. `close()` removes both."""

    def __init__(self, reads: list[Path], writes: list[Path], loopback: bool = False):
        self.name = new_container_name()
        self.sid_pointer = None
        self.sid = ''
        self.granted: list[Path] = []
        self.loopback = loopback
        self.loopback_added = False
        self.closed = False
        self.window_grants = False
        profile = ctypes.c_void_p()
        code = api().CreateAppContainerProfile(self.name, 'Jacket benchmark', 'Sandbox for timed compiler runs', None,
                                               0, ctypes.byref(profile)) & 0xFFFFFFFF
        if code == winapi.HRESULT_ALREADY_EXISTS:
            code = api().DeriveAppContainerSidFromAppContainerName(self.name, ctypes.byref(profile)) & 0xFFFFFFFF
        if code != 0:
            raise ContainerError(f'cannot create an AppContainer profile (HRESULT 0x{code:08X})')
        self.sid_pointer = profile.value
        self.sid = winapi.sid_string(self.sid_pointer)
        atexit.register(self.close)
        try:
            for handle, rights in window_objects():
                winapi.change_window_object_access(handle, self.sid_pointer, rights, winapi.GRANT_ACCESS)
            self.window_grants = True
            for path in reads:
                self.grant(path, write=False)
            for path in writes:
                self.grant(path, write=True, required=True)
            if loopback:
                self.allow_loopback()
        except Exception:
            self.close()
            raise

    def grant(self, path: Path, write: bool, required: bool = False) -> None:
        path = Path(path)
        if not path.exists():
            return
        reject_broad(path)
        done = subprocess.run(grant_command(path, self.sid, write), capture_output=True, text=True, encoding="utf-8")
        if done.returncode == 0:
            self.granted.append(path)
        elif required:
            raise ContainerError(f'cannot grant the container access to {path}: {(done.stderr or done.stdout).strip()}')
        # A read grant can fail on a folder everyone already reads (Program Files, a protected install):
        # the container reads it through ALL APPLICATION PACKAGES, so a failed grant is not an error.

    def allow_loopback(self) -> None:
        done = subprocess.run(loopback_command(self.sid, True), capture_output=True, text=True, encoding="utf-8")
        if done.returncode != 0:
            raise ContainerError('cannot exempt the container from the loopback block (run the benchmark from an '
                                 f'elevated prompt, or pass --no-sandbox): {(done.stdout + done.stderr).strip()[:200]}')
        self.loopback_added = True

    def close(self) -> None:
        if self.closed:
            return
        self.closed = True
        for path in self.granted:
            if path.exists():
                subprocess.run(revoke_command(path, self.sid), capture_output=True, text=True, encoding="utf-8")
        if self.loopback_added:
            subprocess.run(loopback_command(self.sid, False), capture_output=True, text=True, encoding="utf-8")
        if self.window_grants:
            for handle, _ in window_objects():
                winapi.change_window_object_access(handle, self.sid_pointer, 0, winapi.REVOKE_ACCESS)
        if self.sid_pointer:
            api().DeleteAppContainerProfile(self.name)
            api().FreeSid(self.sid_pointer)
            self.sid_pointer = None


@functools.cache
def unavailable_reason() -> str:
    """'' when an AppContainer can be created and run a program here, otherwise why not. It really tries:
    a profile with no folder grants runs `whoami.exe` and the exit code is checked."""
    if sys.platform != 'win32':
        return f'no AppContainer on {sys.platform}'
    if sys.getwindowsversion().major < 10:
        return 'AppContainers need Windows 10 or later'
    if not shutil.which('icacls'):
        return 'icacls is missing'
    try:
        from bench import winjob
        container = AppContainer([], [])
    except (ContainerError, OSError) as error:
        return f'cannot create an AppContainer: {error}'
    try:
        # whoami loads user32, as most programs do; cmd.exe does not, and would pass where they fail.
        command = [os.path.join(os.environ.get('SystemRoot', r'C:\Windows'), 'System32', 'whoami.exe')]
        with open(os.devnull, 'rb') as stdin, open(os.devnull, 'wb') as out:
            result = winjob.run(command, os.environ.get('SystemRoot'), None, stdin, out, out, 30, container.sid_pointer)
        if result.returncode != 0:
            return f'a program in the AppContainer exited with {result.returncode:#x}'
        return ''
    except OSError as error:
        return f'a program cannot start in an AppContainer: {error}'
    finally:
        container.close()


def prompt_changes(before: dict[str, str], output: str) -> dict[str, str]:
    """The variables in `set` output (`NAME=value` lines) that are new or differ from `before`. Names
    compare without case, as Windows compares them, and keep the spelling `before` has: `Path` from
    `set` replaces `PATH` rather than sitting beside it."""
    known = {name.upper(): (name, value) for name, value in before.items()}
    changes = {}
    for line in output.splitlines():
        name, equals, value = line.partition('=')
        if not (equals and name):
            continue
        spelled, old = known.get(name.upper(), (name, None))
        if old != value:
            changes[spelled] = value
    return changes


@functools.cache
def developer_prompt() -> dict[str, str]:
    """What a Visual Studio developer prompt for this machine's CPU adds to the environment, or {} when
    the environment already is one or no Visual Studio with the C++ tools is installed."""
    if os.environ.get('VSCMD_ARG_TGT_ARCH') and os.environ.get('LIB'):
        return {}
    installer = Path(os.environ.get('ProgramFiles(x86)', r'C:\Program Files (x86)')) / 'Microsoft Visual Studio' / 'Installer'
    found = subprocess.run([str(installer / 'vswhere.exe'), '-latest', '-products', '*', '-requires',
                            'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', '-property', 'installationPath'],
                           capture_output=True, text=True, encoding='utf-8') if (installer / 'vswhere.exe').exists() else None
    if not found or found.returncode != 0 or not found.stdout.strip():
        return {}
    vcvars = Path(found.stdout.strip().splitlines()[0]) / 'VC' / 'Auxiliary' / 'Build' / 'vcvarsall.bat'
    arch = 'arm64' if os.environ.get('PROCESSOR_ARCHITECTURE', '').upper() == 'ARM64' else 'x64'
    shown = subprocess.run(f'"{vcvars}" {arch} >nul && set', shell=True, capture_output=True, text=True, encoding="utf-8")
    return prompt_changes(dict(os.environ), shown.stdout) if shown.returncode == 0 else {}
