"""The hardware facts a published benchmark page shows about the machine that ran it.

Every probe lives here, one per operating system (`sysctl` and `diskutil` on macOS, `/proc`, `/sys`, `findmnt`
and `lsblk` on Linux, PowerShell CIM on Windows). A fact a probe cannot read is None, never an error. Nothing
that names the machine or its owner is read: no host name, user name, address or serial number.
"""
from __future__ import annotations

import json
import os
import platform
import plistlib
import re
import subprocess
import sys
from pathlib import Path

from toolkit.host import host_cpu, host_os

HOST_FIELDS = ('os', 'os_version', 'arch', 'cpu', 'cores', 'threads', 'ram_gib', 'disk')


def run_text(argv: list[str], timeout: float = 30, env: dict[str, str] | None = None) -> str:
    """What `argv` printed, or '' when it is missing, fails or hangs."""
    try:
        done = subprocess.run(argv, capture_output=True, text=True, timeout=timeout, stdin=subprocess.DEVNULL, env=env)
    except (OSError, subprocess.SubprocessError):
        return ''
    return done.stdout.strip() if done.returncode == 0 else ''


def to_int(text: str) -> int | None:
    return int(text) if text.strip().isdigit() else None


def gib(byte_count: int | None) -> float | None:
    """Bytes as GiB with one decimal, or None.

    >>> gib(17179869184)
    16.0
    """
    return round(byte_count / 2**30, 1) if byte_count else None


def platform_name() -> str:
    """`<os>-<cpu>`, such as `macos-arm64`, `linux-x64` or `windows-x64`."""
    return f'{host_os()}-{host_cpu()}'


def probe(where: Path) -> dict:
    """The host block: OS and version, CPU model, physical cores and threads, RAM, and the kind of disk
    `where` is on (SSD, NVMe, HDD). Unknown values are None.

    >>> sorted(probe(Path('.')))[:3]
    ['arch', 'cores', 'cpu']
    """
    if sys.platform == 'darwin':
        facts = macos(where)
    elif sys.platform == 'win32':
        facts = windows(where)
    else:
        facts = linux(where)
    facts = {**{name: None for name in HOST_FIELDS}, **facts}
    facts['arch'] = host_cpu()
    facts['threads'] = facts['threads'] or os.cpu_count()
    return {name: facts[name] for name in HOST_FIELDS}


# ------------------------------------------------------------------------------------------- macOS

def macos(where: Path) -> dict:
    return {'os': 'macOS', 'os_version': run_text(['sw_vers', '-productVersion']) or None,
            'cpu': run_text(['sysctl', '-n', 'machdep.cpu.brand_string']) or None,
            'cores': to_int(run_text(['sysctl', '-n', 'hw.physicalcpu'])),
            'threads': to_int(run_text(['sysctl', '-n', 'hw.logicalcpu'])),
            'ram_gib': gib(to_int(run_text(['sysctl', '-n', 'hw.memsize']))),
            'disk': macos_disk(where)}


def macos_disk(where: Path) -> str | None:
    """The kind of the volume `where` is on: `df` names its device, `diskutil info -plist` describes it."""
    lines = run_text(['df', '-P', str(where)]).splitlines()
    device = lines[-1].split()[0] if len(lines) > 1 else ''
    if not device.startswith('/dev/'):
        return None
    try:
        info = plistlib.loads(run_text(['diskutil', 'info', '-plist', device]).encode())
    except (ValueError, plistlib.InvalidFileException):
        return None
    return disk_kind(info.get('SolidState'), str(info.get('BusProtocol', '')))


def disk_kind(solid_state: bool | None, bus: str) -> str | None:
    """'NVMe', 'SSD' or 'HDD' from what the system reports, None when it reports neither.

    >>> disk_kind(True, 'Apple Fabric'), disk_kind(True, 'USB'), disk_kind(False, 'SATA'), disk_kind(None, '')
    ('NVMe', 'SSD', 'HDD', None)
    """
    if solid_state is None and not bus:
        return None
    if 'nvme' in bus.lower() or 'fabric' in bus.lower():
        return 'NVMe'
    if solid_state is None:
        return None
    return 'SSD' if solid_state else 'HDD'


# ------------------------------------------------------------------------------------------- Linux

def linux(where: Path) -> dict:
    cpuinfo = read(Path('/proc/cpuinfo'))
    name, version = linux_release()
    return {'os': name, 'os_version': version, 'cpu': cpu_model(cpuinfo), 'cores': physical_cores(cpuinfo),
            'threads': to_int(run_text(['nproc'])), 'ram_gib': gib(mem_total_bytes(read(Path('/proc/meminfo')))),
            'disk': linux_disk(where)}


def read(path: Path) -> str:
    try:
        return path.read_text(encoding='utf-8', errors='replace')
    except OSError:
        return ''


def cpu_model(cpuinfo: str) -> str | None:
    """The `model name` line (x86), or `Model` / `Hardware` on boards that have no model name.

    >>> cpu_model('processor\\t: 0\\nmodel name\\t: AMD Ryzen 9 7950X 16-Core Processor\\n')
    'AMD Ryzen 9 7950X 16-Core Processor'
    """
    for key in ('model name', 'Model', 'Hardware'):
        for line in cpuinfo.splitlines():
            name, _, value = line.partition(':')
            if name.strip() == key and value.strip():
                return value.strip()
    return None


def physical_cores(cpuinfo: str) -> int | None:
    """Distinct (physical id, core id) pairs of `/proc/cpuinfo`, None when it has none (arm64 kernels).

    >>> physical_cores('physical id\\t: 0\\ncore id\\t: 0\\n\\nphysical id\\t: 0\\ncore id\\t: 0\\n')
    1
    """
    pairs, current = set(), {}
    for line in [*cpuinfo.splitlines(), '']:
        if not line.strip():
            if 'core id' in current:
                pairs.add((current.get('physical id'), current['core id']))
            current = {}
            continue
        name, _, value = line.partition(':')
        current[name.strip()] = value.strip()
    return len(pairs) or None


def mem_total_bytes(meminfo: str) -> int | None:
    """`MemTotal` of `/proc/meminfo`, in bytes.

    >>> mem_total_bytes('MemTotal:       16384 kB\\n')
    16777216
    """
    match = re.search(r'^MemTotal:\s+(\d+)\s*kB', meminfo, re.MULTILINE)
    return int(match[1]) * 1024 if match else None


def linux_release() -> tuple[str, str | None]:
    """The distribution's `NAME` and `VERSION_ID` from os-release; `Linux` and the kernel release otherwise."""
    fields = {}
    for line in read(Path('/etc/os-release')).splitlines():
        name, _, value = line.partition('=')
        fields[name] = value.strip().strip('"')
    return fields.get('NAME') or 'Linux', fields.get('VERSION_ID') or platform.release() or None


def whole_disk(lsblk: str) -> str | None:
    """The first `disk` in `lsblk -nsro NAME,TYPE` output, which lists a device and then what it sits on
    (a partition, an LVM volume or a RAID member), down to the disk.

    >>> whole_disk('ubuntu--vg-ubuntu--lv lvm\\nnvme0n1p3 part\\nnvme0n1 disk\\n')
    'nvme0n1'
    """
    for line in lsblk.splitlines():
        name, _, kind = line.strip().partition(' ')
        if kind.strip() == 'disk':
            return name
    return None


def linux_disk(where: Path) -> str | None:
    """The whole disk under the filesystem `where` is on: NVMe by its name, otherwise `rotational` in sysfs."""
    source = run_text(['findmnt', '-n', '-o', 'SOURCE', '-T', str(where)])
    if not source.startswith('/dev/'):
        return None
    disk = whole_disk(run_text(['lsblk', '-nsro', 'NAME,TYPE', source]))
    if not disk:
        return None
    if disk.startswith('nvme'):
        return 'NVMe'
    rotational = read(Path('/sys/block') / disk / 'queue' / 'rotational').strip()
    return {'0': 'SSD', '1': 'HDD'}.get(rotational)


# ----------------------------------------------------------------------------------------- Windows

POWERSHELL = r'''
$cpus = @(Get-CimInstance Win32_Processor)
$system = Get-CimInstance Win32_ComputerSystem | Select-Object -First 1
$os = Get-CimInstance Win32_OperatingSystem | Select-Object -First 1
$disk = $null
try {
  $letter = (Get-Item -LiteralPath $env:JACKET_BENCH_PATH).PSDrive.Name
  $disk = Get-Partition -DriveLetter $letter | Get-Disk | Get-PhysicalDisk | Select-Object -First 1
} catch {}
[pscustomobject]@{
  cpu = $cpus[0].Name
  cores = ($cpus | Measure-Object NumberOfCores -Sum).Sum
  threads = ($cpus | Measure-Object NumberOfLogicalProcessors -Sum).Sum
  memory = $system.TotalPhysicalMemory
  caption = $os.Caption
  version = $os.Version
  media = [string]$disk.MediaType
  bus = [string]$disk.BusType
} | ConvertTo-Json
'''


def windows(where: Path) -> dict:
    env = {**os.environ, 'JACKET_BENCH_PATH': str(where)}
    return parse_windows(run_text(['powershell', '-NoProfile', '-NonInteractive', '-Command', POWERSHELL],
                                  timeout=120, env=env))


def parse_windows(text: str) -> dict:
    """The host facts from the PowerShell script's JSON.

    >>> parse_windows('{"cpu": "AMD Ryzen 7", "cores": 8, "threads": 16, "memory": 34359738368, "caption": "Microsoft Windows 11 Pro", "version": "10.0.26100", "media": "SSD", "bus": "NVMe"}')['disk']
    'NVMe'
    """
    try:
        data = json.loads(text)
    except ValueError:
        return {'os': 'Windows'}
    caption = (data.get('caption') or '').replace('Microsoft ', '').removeprefix('Windows ').strip()
    version = ' '.join(part for part in (caption, data.get('version')) if part)
    bus, media = str(data.get('bus') or ''), str(data.get('media') or '')
    return {'os': 'Windows', 'os_version': version or None, 'cpu': (data.get('cpu') or '').strip() or None,
            'cores': data.get('cores') or None, 'threads': data.get('threads') or None,
            'ram_gib': gib(data.get('memory')),
            'disk': 'NVMe' if bus.lower() == 'nvme' else {'SSD': 'SSD', 'HDD': 'HDD'}.get(media)}
