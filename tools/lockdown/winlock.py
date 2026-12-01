"""The Windows side of `lockdown.py`: a service that owns the locked folder and a launcher per binary.

`lock` (from an elevated prompt):

1. Builds `broker_win.c` and `launcher_win.c` with the Visual Studio C++ tools.
2. Installs the broker as the service `lockdown-ACCOUNT`, which runs as its own virtual account
   (`NT SERVICE\\lockdown-ACCOUNT`): no password, no logon, no profile to find in the sign-in list.
3. Makes that account the owner of FOLDER and gives it, SYSTEM and two AppContainers (without and with
   loopback) the only access. Nobody else, you included, can read it.
4. Installs a copy of the launcher per executable in BIN as `%ProgramFiles%\\lockdown\\ACCOUNT\\launchers\\NAME.exe`.

A launcher sends its binary's name, arguments, environment and paths to the broker over a pipe that only
you can open. The broker runs the binary as the account inside an AppContainer (`broker_win.c`).
"""
from __future__ import annotations

import ctypes
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path, PureWindowsPath

HERE = Path(__file__).resolve().parent
ROOT = Path(os.environ.get('ProgramFiles', r'C:\Program Files')) / 'lockdown'
DATA = Path(os.environ.get('ProgramData', r'C:\ProgramData')) / 'lockdown'
SYSTEM_SID = 'S-1-5-18'
ADMINISTRATORS_SID = 'S-1-5-32-544'
RUNNING = 4


def die(message: str) -> None:
    sys.exit(f'lockdown: {message}')


def run(*command: str, check: bool = True) -> subprocess.CompletedProcess:
    done = subprocess.run(command, capture_output=True, text=True, errors='replace')
    if check and done.returncode != 0:
        die(f'{" ".join(command)} failed: {(done.stdout + done.stderr).strip()}')
    return done


# ------------------------------------------------------------------------------------------- names

def service_name(account: str) -> str:
    return f'lockdown-{account}'


def container_names(account: str) -> tuple[str, str]:
    """The AppContainers a run uses: without the network, and with loopback."""
    return f'lockdown.{account}', f'lockdown.{account}.lo'


def pipe_name(account: str) -> str:
    return rf'\\.\pipe\lockdown-{account}'


def install_folder(account: str, root: Path = ROOT) -> Path:
    return root / account


def launchers_folder(account: str, root: Path = ROOT) -> Path:
    return install_folder(account, root) / 'launchers'


def is_installed_launcher(path: Path, root: Path = ROOT) -> bool:
    """`path` is `ROOT\\ACCOUNT\\launchers\\NAME.exe`. Program Files is writable only by administrators,
    so a path there is one `lock` made."""
    parts = [os.path.normcase(str(part)) for part in (path.parent.parent.parent, path.parent.name)]
    return parts == [os.path.normcase(str(root)), 'launchers'] and path.suffix.lower() == '.exe'


# ------------------------------------------------------------------------------------ text builders

def config_text(user_sid: str, folder: Path, account: str, binaries: dict[str, Path], grants: Path) -> str:
    """The broker's configuration (see `broker_win.c`)."""
    plain, loopback = container_names(account)
    lines = [f'user={user_sid}', f'folder={folder}', f'container={plain}', f'container.loopback={loopback}',
             f'grants={grants}']
    lines += [f'binary={name}\t{path}' for name, path in sorted(binaries.items())]
    return '\n'.join(lines) + '\n'


def lock_commands(folder: Path, service_sid: str, container_sids: list[str]) -> list[list[str]]:
    """The `icacls` runs that hand `folder` to the service: it becomes the owner (the owner can always
    change permissions, so it must not stay with you), inheritance from above is cut, and only SYSTEM, the
    service and the containers are listed. Everything inside inherits from `folder`."""
    grants = [f'*{SYSTEM_SID}:(OI)(CI)F', f'*{service_sid}:(OI)(CI)F', *(f'*{sid}:(OI)(CI)RX' for sid in container_sids)]
    folder_text = str(folder)
    return [
        ['takeown', '/F', folder_text, '/R', '/D', 'Y'],
        ['icacls', folder_text, '/inheritance:r'],
        ['icacls', folder_text, '/grant:r', *grants],
        ['icacls', str(folder / '*'), '/reset', '/T', '/C', '/Q'],
        ['icacls', folder_text, '/setowner', f'*{service_sid}', '/T', '/C', '/Q'],
    ]


def unlock_commands(folder: Path, user_sid: str) -> list[list[str]]:
    """The runs that give `folder` back: administrators take ownership, permissions are reset to what
    the folder above gives, and the original user owns it again."""
    folder_text = str(folder)
    return [
        ['takeown', '/F', folder_text, '/R', '/D', 'Y'],
        ['icacls', folder_text, '/reset', '/T', '/C', '/Q'],
        ['icacls', folder_text, '/setowner', f'*{user_sid}', '/T', '/C', '/Q'],
    ]


def data_folder_commands(folder: Path, service_sid: str) -> list[list[str]]:
    """Lets only the service (and administrators) write the list of grants it makes."""
    return [['icacls', str(folder), '/inheritance:r', '/grant:r', f'*{SYSTEM_SID}:(OI)(CI)F',
             f'*{ADMINISTRATORS_SID}:(OI)(CI)F', f'*{service_sid}:(OI)(CI)M']]


def service_command(account: str, install: Path) -> list[str]:
    name = service_name(account)
    install = PureWindowsPath(install)
    broker = install / 'broker.exe'
    config = install / 'config.txt'
    return ['sc.exe', 'create', name, 'binPath=', f'"{broker}" --service {account} "{config}"',
            'obj=', f'NT SERVICE\\{name}', 'start=', 'auto', 'DisplayName=', f'Locked folder {account}']


def revoke_command(path: Path, sids: list[str]) -> list[str]:
    return ['icacls', str(path), '/remove:g', *(f'*{sid}' for sid in sids)]


# ------------------------------------------------------------------------------------ Windows calls

def is_admin() -> bool:
    return bool(ctypes.windll.shell32.IsUserAnAdmin())


def user_sid() -> str:
    """The SID of the user running this process."""
    done = run('whoami', '/user', '/fo', 'csv', '/nh')
    return re.search(r'S-1-[0-9-]+', done.stdout).group(0)


def container_sid(name: str) -> str:
    """The SID of the AppContainer called `name`; it derives from the name, no profile is needed."""
    userenv, advapi = ctypes.WinDLL('userenv'), ctypes.WinDLL('advapi32')
    sid = ctypes.c_void_p()
    userenv.DeriveAppContainerSidFromAppContainerName.argtypes = [ctypes.c_wchar_p, ctypes.POINTER(ctypes.c_void_p)]
    if userenv.DeriveAppContainerSidFromAppContainerName(name, ctypes.byref(sid)) != 0:
        die(f'cannot derive the AppContainer SID for {name}')
    text = ctypes.c_wchar_p()
    advapi.ConvertSidToStringSidW.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_wchar_p)]
    advapi.ConvertSidToStringSidW(sid, ctypes.byref(text))
    return text.value


def service_sid(name: str) -> str:
    done = run('sc.exe', 'showsid', name)
    match = re.search(r'S-1-5-80-[0-9-]+', done.stdout)
    if not match:
        die(f'cannot read the SID of the service {name}: {done.stdout.strip()}')
    return match.group(0)


def service_state(name: str) -> int | None:
    """The service's state code (4 is running), or None when it does not exist."""
    done = run('sc.exe', 'query', name, check=False)
    match = re.search(r'STATE\s*:\s*(\d+)', done.stdout)
    return int(match.group(1)) if match else None


def wait_for_state(name: str, state: int | None, seconds: float = 20.0) -> bool:
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if service_state(name) == state:
            return True
        time.sleep(0.2)
    return False


def visual_studio_environment() -> dict[str, str]:
    """The environment of an x64 Visual Studio prompt, for `cl`."""
    if shutil.which('cl') and os.environ.get('INCLUDE'):
        return dict(os.environ)
    vswhere = Path(os.environ.get('ProgramFiles(x86)', r'C:\Program Files (x86)')) / 'Microsoft Visual Studio/Installer/vswhere.exe'
    if not vswhere.exists():
        die('the Visual Studio C++ tools are not installed (needed to build the broker)')
    found = run(str(vswhere), '-latest', '-products', '*', '-requires', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64',
                '-property', 'installationPath').stdout.strip()
    if not found:
        die('the Visual Studio C++ tools are not installed (needed to build the broker)')
    batch = Path(found) / 'VC/Auxiliary/Build/vcvars64.bat'
    done = subprocess.run(f'cmd /c ""{batch}" >nul && set"', capture_output=True, text=True, errors='replace')
    environment = dict(line.split('=', 1) for line in done.stdout.splitlines() if '=' in line)
    if 'INCLUDE' not in environment:
        die(f'{batch} did not set up the compiler')
    return environment


def build_helpers(output: Path) -> tuple[Path, Path]:
    """Builds the broker and the launcher into `output`; returns their paths."""
    environment = visual_studio_environment()
    output.mkdir(parents=True, exist_ok=True)
    built = []
    for source, libraries in (('broker_win.c', ['advapi32.lib', 'userenv.lib']), ('launcher_win.c', ['shell32.lib'])):
        target = output / (source.removesuffix('_win.c') + '.exe')
        done = subprocess.run(['cl', '/nologo', '/W4', '/WX', '/O2', '/D_CRT_SECURE_NO_WARNINGS', f'/Fo{output}\\',
                               f'/Fe{target}', str(HERE / source), *libraries],
                              capture_output=True, text=True, errors='replace', env=environment)
        if done.returncode != 0:
            die(f'building {source} failed:\n{done.stdout}{done.stderr}')
        built.append(target)
    return built[0], built[1]


def binaries(bin_folder: Path) -> list[Path]:
    """Every program (`.exe`) in `bin_folder`."""
    found = []
    for path in sorted(bin_folder.iterdir()):
        if path.is_symlink() or not path.is_file() or path.suffix.lower() != '.exe':
            continue
        with path.open('rb') as file:
            if file.read(2) == b'MZ':
                found.append(path)
    return found


# ------------------------------------------------------------------------------------ the commands

def lock(folder: Path, bin_folder: Path, account: str) -> None:
    if not is_admin():
        die('run from an elevated prompt (Run as administrator)')
    if folder == Path(folder.anchor) or folder == Path.home().resolve():
        die(f'refusing to lock {folder}')
    if not bin_folder.is_dir():
        die(f'{bin_folder} is not a folder (pass --bin)')
    found = binaries(bin_folder)
    if not found:
        die(f'no .exe in {bin_folder}')
    name = service_name(account)
    if service_state(name) is not None:
        die(f'{account} is already locked; unlock it first')

    install = install_folder(account)
    launchers = launchers_folder(account)
    with tempfile.TemporaryDirectory() as scratch:
        broker, launcher = build_helpers(Path(scratch))
        launchers.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(broker, install / 'broker.exe')
        for binary in found:
            shutil.copyfile(launcher, launchers / binary.name)

    user = user_sid()
    grants = DATA / account / 'grants.txt'
    (DATA / account).mkdir(parents=True, exist_ok=True)
    grants.touch()
    (install / 'config.txt').write_text(config_text(user, folder, account, {b.name: b for b in found}, grants),
                                        encoding='utf-8', newline='\n')

    run(*service_command(account, install))
    run('sc.exe', 'sidtype', name, 'unrestricted')
    service = service_sid(name)
    containers = [container_sid(c) for c in container_names(account)]
    for command in data_folder_commands(DATA / account, service):
        run(*command)
    for command in lock_commands(folder, service, containers):
        run(*command)
    run('CheckNetIsolation', 'LoopbackExempt', '-a', f'-p={containers[1]}')
    run('sc.exe', 'start', name)
    if not wait_for_state(name, RUNNING):
        die(f'the service {name} did not start; see Event Viewer > Windows Logs > Application')
    print(f'locked {folder}: only the service {name} can read it')
    for binary in found:
        print(f'launcher {launchers / binary.name} runs {binary}')


def unlock(folder: Path, account: str) -> None:
    if not is_admin():
        die('run from an elevated prompt (Run as administrator)')
    name = service_name(account)
    install = install_folder(account)
    config = {}
    if (install / 'config.txt').is_file():
        for line in (install / 'config.txt').read_text(encoding='utf-8').splitlines():
            key, _, value = line.partition('=')
            config.setdefault(key, value)
    user = config.get('user') or user_sid()
    if service_state(name) is not None:
        service = service_sid(name)
        run('sc.exe', 'stop', name, check=False)
        wait_for_state(name, 1)
        run('sc.exe', 'delete', name)
    else:
        service = ''
    containers = [container_sid(c) for c in container_names(account)]
    run('CheckNetIsolation', 'LoopbackExempt', '-d', f'-p={containers[1]}', check=False)

    # The paths the broker granted to the containers and the service.
    grants = DATA / account / 'grants.txt'
    if grants.is_file():
        for line in sorted(set(grants.read_text(encoding='utf-8', errors='replace').splitlines())):
            path = Path(line)
            if line and path.exists():
                run(*revoke_command(path, [*containers, *([service] if service else [])]), check=False)
    for command in unlock_commands(folder, user):
        run(*command)
    shutil.rmtree(install, ignore_errors=True)
    shutil.rmtree(DATA / account, ignore_errors=True)
    print(f'unlocked {folder}; removed the launchers in {launchers_folder(account)} and the service {name}')


def status(account: str | None) -> None:
    if not ROOT.is_dir():
        print('nothing is locked')
        return
    for directory in sorted(p for p in ROOT.iterdir() if p.is_dir()):
        if account and directory.name != account:
            continue
        state = service_state(service_name(directory.name))
        print(f'{directory.name}: service {"running" if state == RUNNING else "missing" if state is None else f"state {state}"}')
        for launcher in sorted((directory / 'launchers').glob('*.exe')):
            print(f'  {launcher}')

