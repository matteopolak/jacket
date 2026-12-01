#!/usr/bin/env python3
"""Lock a folder so only the binaries in one of its folders can read it (run with sudo; on Windows, elevated).

    sudo python3 tools/lockdown/lockdown.py lock FOLDER [--bin BIN] [--account _name] [--move]
    sudo python3 tools/lockdown/lockdown.py unlock FOLDER [--account _name]
    python3 tools/lockdown/lockdown.py status [--account _name]

On Windows (see `winlock.py`) the account is a service that owns FOLDER and each binary gets a launcher
that asks it to run the binary in an AppContainer; `--move` does not apply.

`lock` gives FOLDER to a hidden system account (made if missing) with no access for anyone else, and
builds a set-user-ID launcher (`launcher.c`) for every executable in BIN (default `FOLDER/bin`; a
relative BIN is inside FOLDER). A launcher runs its binary as the account inside a sandbox that can
read FOLDER; pass the launcher wherever the binary was used. Nothing else can read FOLDER: not you,
and not what the binary writes and you run later.

On macOS an account that never logs in cannot be granted access to external drives (the Removable
Volumes privacy setting), so a FOLDER on one must move to the internal disk: `--move` moves it to
/usr/local/lockdown/ACCOUNT/. `unlock` gives FOLDER back to the user who ran sudo and removes the
launchers and the account; it does not move FOLDER back.

See docs/tools/lockdown.md.
"""
from __future__ import annotations

import argparse
import os
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

if sys.platform != 'win32':
    import pwd

HERE = Path(__file__).resolve().parent
LAUNCHERS = Path('/usr/local/libexec/lockdown')
MOVED = Path('/usr/local/lockdown')
MACHO = (b'\xcf\xfa\xed\xfe', b'\xce\xfa\xed\xfe', b'\xca\xfe\xba\xbe')
ELF = b'\x7fELF'


def die(message: str) -> None:
    sys.exit(f'lockdown: {message}')


def run(*command: str) -> str:
    done = subprocess.run(command, capture_output=True, text=True)
    if done.returncode != 0:
        die(f'{" ".join(command)} failed: {(done.stderr or done.stdout).strip()}')
    return done.stdout


def default_account(folder: Path) -> str:
    return '_' + re.sub(r'[^a-z0-9]+', '', folder.name.lower())[:28]


def account_exists(name: str) -> bool:
    try:
        pwd.getpwnam(name)
        return True
    except KeyError:
        return False


def create_account(name: str) -> None:
    if account_exists(name):
        return
    if sys.platform == 'darwin':
        used = {int(line.split()[-1]) for kind, key in (('/Users', 'UniqueID'), ('/Groups', 'PrimaryGroupID'))
                for line in run('dscl', '.', '-list', kind, key).splitlines() if line.split()[-1].lstrip('-').isdigit()}
        number = next((n for n in range(300, 500) if n not in used), None)
        if number is None:
            die('no free system account ID below 500')
        for path, key, value in ((f'/Groups/{name}', 'PrimaryGroupID', str(number)),
                                 (f'/Users/{name}', 'UniqueID', str(number)),
                                 (f'/Users/{name}', 'PrimaryGroupID', str(number)),
                                 (f'/Users/{name}', 'UserShell', '/usr/bin/false'),
                                 (f'/Users/{name}', 'NFSHomeDirectory', '/var/empty'),
                                 (f'/Users/{name}', 'RealName', 'Locked folder'),
                                 (f'/Users/{name}', 'IsHidden', '1')):
            run('dscl', '.', '-create', path, key, value)
    else:
        run('useradd', '--system', '--user-group', '--no-create-home', '--home-dir', '/nonexistent',
            '--shell', '/usr/sbin/nologin', '--comment', 'Locked folder', name)
    print(f'created the hidden account {name}')


def delete_account(name: str) -> None:
    if not account_exists(name):
        return
    if sys.platform == 'darwin':
        run('dscl', '.', '-delete', f'/Users/{name}')
        subprocess.run(['dscl', '.', '-delete', f'/Groups/{name}'], capture_output=True)
    else:
        run('userdel', name)
    print(f'deleted the account {name}')


def on_external_drive(folder: Path) -> bool:
    """macOS: the volume holding `folder` is external or removable."""
    device = '/dev/' + run('stat', '-f', '%Sd', str(folder)).strip()
    info = plistlib.loads(run('diskutil', 'info', '-plist', device).encode())
    if info.get('Internal') is False or info.get('RemovableMedia') or info.get('Ejectable'):
        return True
    return False


def check_ownership(folder: Path) -> None:
    """macOS: permissions on a volume are ignored until ownership is enabled on it."""
    device = '/dev/' + run('stat', '-f', '%Sd', str(folder)).strip()
    info = plistlib.loads(run('diskutil', 'info', '-plist', device).encode())
    if info.get('GlobalPermissionsEnabled') is False:
        die(f'ownership is off on {device}; run: sudo diskutil enableOwnership {info.get("MountPoint", device)}')


def binaries(bin_folder: Path) -> list[Path]:
    """Every executable in `bin_folder` this system runs natively (links are left out: they point
    elsewhere)."""
    found = []
    for path in sorted(bin_folder.iterdir()):
        if path.is_symlink() or not path.is_file() or not os.access(path, os.X_OK):
            continue
        with path.open('rb') as file:
            magic = file.read(4)
        if magic in (MACHO if sys.platform == 'darwin' else (ELF,)):
            found.append(path)
    return found


def build_launcher(folder: Path, binary: Path, account: str, target: Path) -> None:
    with tempfile.TemporaryDirectory() as scratch:
        built = Path(scratch) / 'launcher'
        run('cc', '-O2', '-Wall', '-Wextra', '-Werror', f'-DFOLDER="{folder}"', f'-DBINARY="{binary}"',
            str(HERE / 'launcher.c'), '-o', str(built))
        shutil.copyfile(built, target)
    owner = pwd.getpwnam(account)
    os.chown(target, owner.pw_uid, owner.pw_gid)
    os.chmod(target, 0o4711)


def check_reachable(folder: Path) -> None:
    """The account must be able to open every folder above FOLDER."""
    for parent in folder.parents:
        if not parent.stat().st_mode & 0o001:
            die(f'other accounts cannot open {parent}, so the account could not reach {folder}')


def lock(folder: Path, bin_folder: Path, account: str, move: bool) -> None:
    relative_bin = bin_folder.relative_to(folder) if bin_folder.is_relative_to(folder) else None
    if sys.platform == 'darwin' and on_external_drive(folder):
        if not move:
            die(f'{folder} is on an external drive. macOS lets an account that never logs in read no external '
                f'drive, so the locked folder must live on the internal disk. Pass --move to move it to '
                f'{MOVED / account}/.')
        if relative_bin is None:
            die(f'--move needs BIN inside {folder}')
        destination = MOVED / account / folder.name
        if destination.exists():
            die(f'{destination} already exists')
        destination.parent.mkdir(parents=True, exist_ok=True)
        os.chmod(destination.parent, 0o755)
        print(f'moving {folder} to {destination}')
        run('ditto', str(folder), str(destination))
        shutil.rmtree(folder)
        folder = destination
        bin_folder = folder / relative_bin
    if sys.platform == 'darwin':
        check_ownership(folder)
    check_reachable(folder)
    if not bin_folder.is_dir():
        die(f'{bin_folder} is not a folder (pass --bin)')
    found = binaries(bin_folder)
    if not found:
        die(f'no executable in {bin_folder}')

    create_account(account)
    owner = pwd.getpwnam(account)
    run('chown', '-R', f'{owner.pw_uid}:{owner.pw_gid}', str(folder))
    run('chmod', '-R', 'u+rwX,go-rwx', str(folder))

    LAUNCHERS.mkdir(parents=True, exist_ok=True)
    os.chmod(LAUNCHERS, 0o755)
    directory = LAUNCHERS / account
    if directory.is_file():  # an older layout kept one launcher per account
        directory.unlink()
    directory.mkdir(exist_ok=True)
    os.chmod(directory, 0o755)
    print(f'locked {folder}: only {account} can read it')
    for binary in found:
        target = directory / binary.name
        build_launcher(folder, binary, account, target)
        print(f'launcher {target} runs {binary}')


def unlock(folder: Path, account: str) -> None:
    user = os.environ['SUDO_USER']
    run('chown', '-R', f'{user}:', str(folder))
    run('chmod', '-R', 'u+rwX,go+rX', str(folder))
    shutil.rmtree(LAUNCHERS / account, ignore_errors=True)
    delete_account(account)
    print(f'unlocked {folder} for {user}; removed the launchers in {LAUNCHERS / account}')


def status(account: str | None) -> None:
    if not LAUNCHERS.is_dir():
        print('nothing is locked')
        return
    for directory in sorted(LAUNCHERS.iterdir()):
        if account and directory.name != account:
            continue
        print(f'{directory.name}: {"account exists" if account_exists(directory.name) else "account missing"}')
        for launcher in sorted(directory.iterdir()) if directory.is_dir() else [directory]:
            print(f'  {launcher}')


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    commands = parser.add_subparsers(dest='command', required=True)
    for name in ('lock', 'unlock'):
        command = commands.add_parser(name)
        command.add_argument('folder', type=Path)
        command.add_argument('--account', help='the account to own FOLDER (default: _ and the folder name)')
    commands.choices['lock'].add_argument('--bin', type=Path, default=Path('bin'),
                                          help='the folder of binaries that may read FOLDER (default: FOLDER/bin)')
    commands.choices['lock'].add_argument('--move', action='store_true',
                                          help='macOS: move a FOLDER on an external drive to the internal disk')
    commands.add_parser('status').add_argument('--account')
    args = parser.parse_args()

    windows = sys.platform == 'win32'
    if not windows and sys.platform != 'darwin' and not sys.platform.startswith('linux'):
        die(f'{sys.platform} is not supported yet')
    if windows:
        import winlock as platform
    else:
        platform = sys.modules[__name__]
    if args.command == 'status':
        platform.status(args.account)
        return
    if not windows and (os.geteuid() != 0 or not os.environ.get('SUDO_USER')):
        die('run with sudo from your own account')
    if windows and getattr(args, 'move', False):
        die('--move is for macOS')
    folder = args.folder.resolve()
    if not folder.is_dir():
        die(f'{folder} is not a folder')
    account = args.account or default_account(folder)
    if not account.startswith('_') or not re.fullmatch(r'_[a-z0-9_-]{1,30}', account):
        die('the account name starts with _ and has only lowercase letters, digits, _ and -')
    if args.command == 'lock':
        bin_folder = (folder / args.bin) if not args.bin.is_absolute() else args.bin
        if windows:
            platform.lock(folder, bin_folder.resolve(), account)
        else:
            lock(folder, bin_folder.resolve(), account, args.move)
    else:
        platform.unlock(folder, account)


if __name__ == '__main__':
    main()
