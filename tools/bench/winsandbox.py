"""The Windows sandbox: an AppContainer without network access, plus the folder grants a run needs.

An AppContainer is a token with a package SID and the capabilities it is given. These have no network (no
`internetClient` capability, and loopback is blocked unless exempted), cannot read the user's profile or
other files, and can read only what their SIDs or `ALL APPLICATION PACKAGES` are granted: the Windows folder
and Program Files already are. With `icacls`, the harness grants the container SID modify access to the
run's scratch folder and takes it away when the sandbox closes. Each folder or file to read (the
compilers' installs, the stdlib, the workload copies) is granted once per run to a capability SID of its
own (`read_capability`), which the containers that may read it hold, with one for the names in each folder
above it (`name_capabilities`).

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
import contextlib
import ctypes
import functools
import os
import secrets
import shutil
import subprocess
import sys
import threading
import uuid
from pathlib import Path

from bench import winapi
from bench.winapi import api

# `icacls` reads a folder's access list, changes it and writes it back: two containers granted the
# same folder at once would lose one of the two grants.
_ACL_CHANGES = threading.Lock()


@contextlib.contextmanager
def machine_wide_lock():
    """Held around an access list change: other processes (test folders, sweeps) grant the same Python install and
    compiler. Nothing to hold off Windows, where only tests reach this with `icacls` replaced."""
    if sys.platform != 'win32':
        yield
        return
    calls = api()
    mutex = calls.CreateMutexW(None, False, 'Global\\jacket-sandbox-access-lists')
    if not mutex:
        winapi.raise_last_error('CreateMutex')
    try:
        # An owner that died leaves the mutex abandoned, which also gives it to this waiter.
        if calls.WaitForSingleObject(mutex, winapi.INFINITE) == winapi.WAIT_FAILED:
            winapi.raise_last_error('WaitForSingleObject')
        try:
            yield
        finally:
            calls.ReleaseMutex(mutex)
    finally:
        calls.CloseHandle(mutex)


def change_access(command: list[str]) -> subprocess.CompletedProcess:
    with _ACL_CHANGES, machine_wide_lock():
        return subprocess.run(command, capture_output=True, text=True, encoding="utf-8")


class ContainerError(RuntimeError):
    pass


def new_container_name() -> str:
    """A profile name for one run: AppContainer names allow letters, digits, dots, dashes and underscores."""
    return f'jacket.bench.{uuid.uuid4().hex[:16]}'


def container_sid_of(name: str):
    """The SID pointer of the AppContainer profile `name`."""
    sid = ctypes.c_void_p()
    code = api().DeriveAppContainerSidFromAppContainerName(name, ctypes.byref(sid)) & 0xFFFFFFFF
    if code != 0:
        raise ContainerError(f'no AppContainer profile {name} (HRESULT 0x{code:08X})')
    return sid.value


def grant_command(path: Path, sid: str, write: bool) -> list[str]:
    """`icacls` arguments that give the container read (or modify) access to `path`; a folder's grant is
    inherited by what is inside it, now and later."""
    rights = 'M' if write else 'RX'
    flags = '(OI)(CI)' if path.is_dir() else ''
    return ['icacls', str(path), '/grant', f'*{sid}:{flags}({rights})']


def list_command(folder: Path, sid: str) -> list[str]:
    """`icacls` arguments that let the container list the names in `folder`, and read nothing in it."""
    return ['icacls', str(folder), '/grant', f'*{sid}:(S,RD)']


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


def change_window_access(sid_pointer, mode: int) -> None:
    """Grants or revokes the container's access to the session's window station and desktop, whose access lists
    are read and written back like a folder's."""
    with machine_wide_lock():
        for handle, rights in window_objects():
            winapi.change_window_object_access(handle, sid_pointer, rights if mode == winapi.GRANT_ACCESS else 0, mode)


def reject_broad(path: Path) -> None:
    """A grant on a drive root or the home folder would undo the sandbox."""
    resolved = path.resolve()
    if resolved == Path(resolved.anchor) or resolved == Path.home().resolve():
        raise ContainerError(f'refusing to grant the container access to {resolved}')


# The capability SID each read-only path is granted to, for as long as this process runs.
READERS: dict[str, str] = {}
_READERS_LOCK = threading.Lock()


def new_capability() -> str:
    return 'S-1-15-3-1024-' + '-'.join(str(secrets.randbits(32)) for _ in range(8))


def read_capability(path: Path) -> str:
    """The capability SID that may read `path`, granted the first time it is asked for and revoked when
    this process exits.

    A grant rewrites the access list of everything inside a folder, so granting each container the
    compiler and the sources again costs seconds per command. Every path has a capability of its own
    and a container holds only those of its own reads, so it reaches what a grant to its package SID
    would let it reach.
    """
    path = Path(path)
    key = str(path.resolve())
    with _READERS_LOCK:
        sid = READERS.get(key)
        if sid is None:
            reject_broad(path)
            sid = new_capability()
            # A read grant can fail on a folder everyone already reads (Program Files, a protected
            # install): a container reads it through ALL APPLICATION PACKAGES, so that is not an error.
            if change_access(grant_command(path, sid, False)).returncode == 0:
                atexit.register(revoke, path, sid)
            READERS[key] = sid
    return sid


def folders_above(path: Path) -> list[Path]:
    """The folders whose names a container that reads `path` may list, nearest first. None for a path in the
    user's profile, whose names stay hidden. Windows itself lets every container list the system drive."""
    path = Path(path).resolve()
    if Path.home().resolve() in path.parents:
        return []
    return [parent for parent in path.parents if str(parent) != os.environ.get('SystemDrive', '') + '\\']


def name_capabilities(path: Path) -> list[str]:
    """The capability SIDs that may list the names in each folder above `path`, granted like `read_capability`'s and
    not inherited: what is in those folders stays closed.

    Windows finds a file's long path name by listing every folder above it, and LLVM's programs ask for their own
    when they start: without this, a `clang` outside Program Files ends with `permission denied`.
    """
    sids = []
    for folder in folders_above(path):
        key = f'names in {folder}'
        with _READERS_LOCK:
            sid = READERS.get(key)
            if sid is None:
                sid = READERS[key] = new_capability()
                # Only its owner or an administrator can change a drive's access list. A program that needs the
                # names then says so itself.
                if change_access(list_command(folder, sid)).returncode == 0:
                    atexit.register(revoke, folder, sid)
        sids.append(sid)
    return sids


def revoke(path: Path, sid: str) -> None:
    if path.exists():
        change_access(revoke_command(path, sid))


class AppContainer:
    """One AppContainer profile, its write grants and the capabilities it reads with (`read_capability`).
    `close()` removes the profile and the write grants."""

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
            change_window_access(self.sid_pointer, winapi.GRANT_ACCESS)
            self.window_grants = True
            # A path listed twice is one capability: `CreateProcess` refuses a repeated one.
            self.capabilities = list(dict.fromkeys(sid for path in map(Path, reads) if path.exists()
                                                   for sid in (read_capability(path), *name_capabilities(path))))
            for path in writes:
                self.grant(path)
            self.security = winapi.security_capabilities(self.sid_pointer, self.capabilities)
            if loopback:
                self.allow_loopback()
        except Exception:
            self.close()
            raise

    def grant(self, path: Path) -> None:
        """Lets this container, and no other, modify `path`."""
        path = Path(path)
        if not path.exists():
            return
        reject_broad(path)
        done = change_access(grant_command(path, self.sid, True))
        if done.returncode != 0:
            raise ContainerError(f'cannot grant the container access to {path}: {(done.stderr or done.stdout).strip()}')
        self.granted.append(path)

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
            revoke(path, self.sid)
        if self.loopback_added:
            subprocess.run(loopback_command(self.sid, False), capture_output=True, text=True, encoding="utf-8")
        if self.window_grants:
            change_window_access(self.sid_pointer, winapi.REVOKE_ACCESS)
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
            result = winjob.run(command, os.environ.get('SystemRoot'), None, stdin, out, out, 30, container.security)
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
