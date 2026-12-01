"""Runs every timed command without network access and with file access limited to what it needs.

A compiler under test runs compile-time code from the workloads, and a downloaded build is a binary
we did not just compile: neither gets the network, the home directory or the
repository. Reads are allowed from the system, the developer tools, the compiler's own install and
the paths given; writes only to the given paths (the run's scratch directory). A program a compiler built
runs in a second sandbox without the compiler's install, so it cannot read the compiler's modules. Every compiler gets
the same sandbox, so its small start-up cost is shared equally.

macOS uses `sandbox-exec` (Seatbelt), Linux `bwrap` (bubblewrap), Windows an AppContainer
(`winsandbox.py`: no capabilities, so no network, with `icacls` grants on the paths given). Elsewhere, or
with `--no-sandbox`, commands run as they are.

A Windows sandbox cannot be a command prefix: the AppContainer is a property of the process being
created. `wrap` returns the command as a `SandboxedCommand` (a list that remembers its sandbox), and
`measure.run_measured` creates it inside the container. Code that hands a wrapped command to some other
launcher would run it unsandboxed, so `sandbox_for` and the commands built on `run_measured` are the
supported paths on Windows.

A sandboxed process cannot start a set-user-ID program, so a compiler that is one (a launcher from
`tools/lockdown`, which runs the compiler as the only account that can read its folder) is not wrapped: it gets
the sandbox's paths as `--read=`/`--write=` arguments before `--` and applies the sandbox itself. It
writes as its own user, so `share_with_launchers` makes the run's folders writable by every user.
On Windows a launcher is a program installed by `lock` under `LOCKDOWN_ROOT`; it asks a service to run the
compiler in an AppContainer. It is not wrapped either: it gets the paths as options, and the service grants
them to the account and the container, so no folder needs sharing.
"""
from __future__ import annotations

import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

# Readable on macOS besides the paths a run is given: the OS, the dynamic linker cache, the developer
# tools the system linker comes from, Homebrew (projects link its libraries; its clang reads its own
# config) and the device files a process opens at start-up.
MACOS_SYSTEM_READS = [
    '/System', '/usr', '/bin', '/sbin', '/Library/Developer', '/Library/Apple', '/Library/Preferences',
    '/Applications/Xcode.app', '/private/etc', '/private/var/db/dyld', '/private/var/db/timezone',
    '/private/var/select', '/dev', '/opt/homebrew', '/usr/local',
]

# Mounted read-only on Linux.
LINUX_SYSTEM_READS = ['/usr', '/bin', '/sbin', '/lib', '/lib64', '/etc']


class SandboxedCommand(list):
    """A command line that must run in `sandbox` (Windows; elsewhere the sandbox is part of the line)."""

    def __init__(self, command, sandbox: 'Sandbox'):
        super().__init__(command)
        self.sandbox = sandbox


@dataclass
class Sandbox:
    reads: list[Path] = field(default_factory=list)
    writes: list[Path] = field(default_factory=list)
    # A server under test and its client share the loopback interface: on macOS only loopback
    # traffic is allowed; Linux shares the host network namespace, since the client runs outside.
    loopback: bool = False
    container: object = field(default=None, repr=False, compare=False)

    def wrap(self, command: list[str]) -> list[str]:
        if command and sys.platform in ('win32', 'darwin') and is_launcher(Path(command[0])):
            return self.launcher_command(command)
        if sys.platform == 'win32':
            return SandboxedCommand(command, self)
        if sys.platform == 'darwin':
            return ['/usr/bin/sandbox-exec', '-p', self.seatbelt_profile(), *command]
        if sys.platform.startswith('linux'):
            return [*self.bwrap_arguments(), *command]
        return command

    def seatbelt_profile(self) -> str:
        # Path traversal (stat of every parent folder) needs metadata reads everywhere; the contents of
        # a file can only be read under an allowed path.
        def subpaths(paths) -> str:
            return ' '.join(f'(subpath {quote(p)})' for p in paths)

        # Seatbelt matches real paths: /var/folders is /private/var/folders.
        reads = [*MACOS_SYSTEM_READS, *developer_app(), *real(self.reads), *real(self.writes)]
        writes = real(self.writes)
        # xcrun (behind `cc` and `xcrun ld`) caches its tool lookups in the per-user temporary folder,
        # whatever TMPDIR says; refused, every lookup takes a second and the link stage looks slow.
        user_temp = str(Path(subprocess.run(['getconf', 'DARWIN_USER_TEMP_DIR'], capture_output=True,
                                            text=True).stdout.strip()).resolve())
        xcrun_cache = f'(regex #"^{re.escape(user_temp)}/xcrun_db")' if user_temp != '.' else ''
        return '\n'.join([
            '(version 1)',
            '(allow default)',
            '(deny network*)',
            *(['(allow network* (local ip "localhost:*") (remote ip "localhost:*"))'] if self.loopback else []),
            '(deny file-read-data)',
            f'(allow file-read-data (literal "/") {xcrun_cache} {subpaths(reads)})',
            '(deny file-write*)',
            f'(allow file-write* (literal "/dev/null") (regex #"^/dev/tty") (regex #"^/dev/fd/") {xcrun_cache} {subpaths(writes)})',
        ])

    def launcher_command(self, command: list[str]) -> list[str]:
        """`command` for a launcher, which applies this sandbox itself."""
        # Windows containers read the system already; the broker grants the rest.
        reads = real(self.reads) if sys.platform == 'win32' else [*MACOS_SYSTEM_READS, *developer_app(), *real(self.reads)]
        return [command[0], *(f'--read={p}' for p in reads), *(f'--write={p}' for p in real(self.writes)),
                *(['--loopback'] if self.loopback else []), '--', *command[1:]]

    def bwrap_arguments(self) -> list[str]:
        arguments = ['bwrap', *([] if self.loopback else ['--unshare-net']), '--die-with-parent',
                     '--dev', '/dev', '--proc', '/proc', '--tmpfs', '/tmp']
        for path in LINUX_SYSTEM_READS:
            if Path(path).exists():
                arguments += ['--ro-bind', path, path]
        for path in self.reads:
            arguments += ['--ro-bind', str(path), str(path)]
        for path in self.writes:
            arguments += ['--bind', str(path), str(path)]
        return arguments

    def container_sid(self):
        """The AppContainer SID pointer for this sandbox (Windows). The container and its folder grants
        are made on first use and removed by `close()`."""
        if self.container is None:
            from bench.winsandbox import AppContainer
            self.container = AppContainer(self.reads, self.writes, self.loopback)
        return self.container.sid_pointer

    def close(self) -> None:
        """Remove what the sandbox set up outside the process (the Windows container and its grants)."""
        if self.container is not None:
            self.container.close()
            self.container = None

    @staticmethod
    def available() -> str:
        """'' when this platform can sandbox, otherwise why not."""
        if sys.platform == 'win32':
            from bench.winsandbox import unavailable_reason
            return unavailable_reason()
        if sys.platform == 'darwin':
            return '' if Path('/usr/bin/sandbox-exec').exists() else '/usr/bin/sandbox-exec is missing'
        if sys.platform.startswith('linux'):
            return '' if shutil.which('bwrap') else 'bwrap (bubblewrap) is not installed'
        return f'no sandbox on {sys.platform}'


def developer_app() -> list[str]:
    """The selected Xcode (`/Applications/Xcode_16.4.app` on CI runners, not only `Xcode.app`),
    which the system linker and xcrun load libraries from."""
    try:
        selected = subprocess.run(['xcode-select', '-p'], capture_output=True, text=True).stdout.strip()
    except OSError:
        return []
    parts = Path(selected).parts
    for index, part in enumerate(parts):
        if part.endswith('.app'):
            return [str(Path(*parts[:index + 1]))]
    return []


# Where `tools/lockdown/lockdown.py lock` installs launchers on Windows: ROOT\ACCOUNT\launchers\NAME.exe.
# Program Files is writable only by administrators, so a program there is one `lock` put there.
LOCKDOWN_ROOT = Path(os.environ.get('ProgramFiles', r'C:\Program Files')) / 'lockdown'


def is_launcher(binary: Path) -> bool:
    """`binary` runs as another account, not as us: a set-user-ID program (macOS, Linux) or a program
    `lock` installed under `LOCKDOWN_ROOT` (Windows)."""
    if sys.platform == 'win32':
        folder = binary.resolve().parent
        return (binary.suffix.lower() == '.exe' and folder.name.lower() == 'launchers'
                and os.path.normcase(str(folder.parent.parent)) == os.path.normcase(str(LOCKDOWN_ROOT)))
    try:
        info = binary.stat()
    except OSError:
        return False
    return bool(info.st_mode & stat.S_ISUID) and info.st_uid != os.getuid()


def share_with_launchers(binaries: list[Path], root: Path) -> None:
    """When one of `binaries` is a launcher, let it write under `root`: every folder and file this
    process and the launcher create from now on is writable by every user, so both can remove what the
    other made. Exits when another user cannot reach `root`."""
    if not any(is_launcher(b) for b in binaries):
        return
    if sys.platform == 'win32':
        # The service grants the account, its container and us full control of each `--write` path itself.
        root.mkdir(parents=True, exist_ok=True)
        return
    os.umask(0)
    root.mkdir(parents=True, exist_ok=True)
    root.chmod(0o777)
    for folder in root.resolve().parents:
        if not folder.stat().st_mode & stat.S_IXOTH:
            sys.exit(f'{root}: other users cannot open {folder}, so a set-user-ID compiler cannot write there; '
                     'use a folder under /private/tmp')


def scratch_folder(prefix: str, binaries: list[Path]) -> Path:
    """A new temporary folder for a run of `binaries`. With a launcher among them it is under
    /private/tmp, which every user can open (the per-user temporary folder is private), and shared."""
    if sys.platform == 'win32' or not any(is_launcher(b) for b in binaries):
        return Path(tempfile.mkdtemp(prefix=prefix))
    folder = Path(tempfile.mkdtemp(prefix=prefix, dir='/private/tmp'))
    share_with_launchers(binaries, folder)
    return folder


def real(paths: list[Path]) -> list[str]:
    return sorted({str(p) for path in paths for p in (Path(path), Path(path).resolve())})


def quote(path: str) -> str:
    return '"' + path.replace('\\', '\\\\').replace('"', '\\"') + '"'


# Credentials a CI job exports (the GitHub token, the Actions runtime and OIDC tokens): untrusted
# code in the sandbox never sees them.
def _credential(name: str) -> bool:
    return name in ('GITHUB_TOKEN', 'GH_TOKEN') or name.startswith(('ACTIONS_RUNTIME_', 'ACTIONS_ID_TOKEN_'))


def environment(scratch: Path) -> dict[str, str]:
    """The environment for sandboxed runs: the caller's without its credentials, with temporary files, jaic's cache (the
    helpers it unpacks before linking) and the user cache folder (`jacket test`'s recorded inputs) inside the scratch
    folder, since the home directory is unreadable. Windows programs read `TEMP` and `TMP`."""
    tmp = scratch / 'tmp'
    cache = scratch / 'cache'
    tmp.mkdir(parents=True, exist_ok=True)
    cache.mkdir(parents=True, exist_ok=True)
    env = {name: value for name, value in os.environ.items() if not _credential(name)}
    env.update(TMPDIR=str(tmp), JAIC_CACHE_DIR=str(cache), XDG_CACHE_HOME=str(cache))
    if sys.platform == 'win32':
        env.update(TEMP=str(tmp), TMP=str(tmp))
    return env
