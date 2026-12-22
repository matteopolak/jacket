"""Runs every timed command without network access and with file access limited to what it needs.

A compiler under test runs compile-time code from the workloads, and a downloaded build is a binary
we did not just compile: neither gets the network, the home directory or the
repository. Reads are allowed from the system, the developer tools, the compiler's own install and
the paths given; writes only to the given paths (the run's scratch directory). A program a compiler built
runs in a second sandbox without the compiler's install, so it cannot read the compiler's modules. Every compiler gets
the same sandbox, so its small start-up cost is shared equally.

macOS uses `sandbox-exec` (Seatbelt), Linux `bwrap` (bubblewrap), Windows an AppContainer
(`winsandbox.py`: no network capability, with `icacls` grants on the paths given). Elsewhere, or
with `--no-sandbox`, commands run as they are.

An AppContainer is a property of the process being created, not a program to run, so on Windows the
prefix is `contain.py`, which creates the command inside the container with the caller's streams,
environment and folder, and exits with its status. Killing it kills the command. `wrap` therefore
works with any launcher on every platform. It returns a `SandboxedCommand` on Windows, which also
keeps the command itself: `measure.run_measured` creates that directly, so what it measures is the
command and not the launcher.
"""
from __future__ import annotations

import os
import re
import shutil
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


LAUNCHER = Path(__file__).with_name('contain.py')


class SandboxedCommand(list):
    """The line that runs `command` in the AppContainer of `sandbox` (Windows). It holds both, for a
    caller that creates the process itself: `command` in `sandbox.security()`."""

    def __init__(self, command, sandbox: 'Sandbox'):
        container = sandbox.made_container()
        super().__init__([sys.executable, '-I', str(LAUNCHER), container.name, ','.join(container.capabilities),
                          *command])
        self.command = list(command)
        self.sandbox = sandbox


@dataclass
class Sandbox:
    reads: list[Path] = field(default_factory=list)
    writes: list[Path] = field(default_factory=list)
    # A server under test and its client share the loopback interface: on macOS only loopback
    # traffic is allowed; Linux shares the host network namespace, since the client runs outside.
    loopback: bool = False
    # Not an init field, so `dataclasses.replace` makes a sandbox with a container of its own.
    container: object = field(default=None, init=False, repr=False, compare=False)

    def wrap(self, command: list[str]) -> list[str]:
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
                                            text=True, encoding='utf-8').stdout.strip()).resolve())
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

    def made_container(self):
        """The AppContainer of this sandbox (Windows). It and its folder grants are made on first use
        and removed by `close()`."""
        if self.container is None:
            from bench.winsandbox import AppContainer
            self.container = AppContainer(self.reads, self.writes, self.loopback)
        return self.container

    def security(self):
        """What `winjob` creates a process in the container with."""
        return self.made_container().security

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
        selected = subprocess.run(['xcode-select', '-p'], capture_output=True, text=True, encoding='utf-8').stdout.strip()
    except OSError:
        return []
    parts = Path(selected).parts
    for index, part in enumerate(parts):
        if part.endswith('.app'):
            return [str(Path(*parts[:index + 1]))]
    return []


def scratch_folder(prefix: str) -> Path:
    """A new temporary folder for a run."""
    return Path(tempfile.mkdtemp(prefix=prefix))


def real(paths: list[Path]) -> list[str]:
    return sorted({str(p) for path in paths for p in (Path(path), Path(path).resolve())})


def quote(path: str) -> str:
    return '"' + path.replace('\\', '\\\\').replace('"', '\\"') + '"'


# Credentials a CI job exports (the GitHub token, the Actions runtime and OIDC tokens): untrusted
# code in the sandbox never sees them.
def _credential(name: str) -> bool:
    return name in ('GITHUB_TOKEN', 'GH_TOKEN') or name.startswith(('ACTIONS_RUNTIME_', 'ACTIONS_ID_TOKEN_'))


def without_credentials(env) -> dict[str, str]:
    return {name: value for name, value in env.items() if not _credential(name)}


sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
def environment(scratch: Path) -> dict[str, str]:
    """The environment for sandboxed runs: the caller's without its credentials, with temporary files, jaic's cache (the
    helpers it unpacks before linking) and the user cache folder (`jacket test`'s recorded inputs) inside the scratch
    folder, since the home directory is unreadable. Windows programs read `TEMP` and `TMP`, and get a developer prompt's
    variables, since a container cannot search for Visual Studio."""
    tmp = scratch / 'tmp'
    cache = scratch / 'cache'
    tmp.mkdir(parents=True, exist_ok=True)
    cache.mkdir(parents=True, exist_ok=True)
    env = without_credentials(os.environ)
    env.update(TMPDIR=str(tmp), JAIC_CACHE_DIR=str(cache), XDG_CACHE_HOME=str(cache))
    if sys.platform == 'win32':
        from bench.winsandbox import developer_prompt
        env.update(developer_prompt())
        env.update(TEMP=str(tmp), TMP=str(tmp))
    return env


if __name__ == '__main__':
    # `python3 tools/bench/sandbox.py`: whether this machine can sandbox, and if not, why.
    print(Sandbox.available() or 'available')
