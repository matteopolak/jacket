"""The released toolchain that `wiki.py record` times.

The wiki's numbers come from published release archives only: they are built with profile-guided optimization and
are the same bytes on every machine, so a result can be repeated and compared. `jaic(tag, platform)` downloads
`jacket-<platform>.tar.gz` (`.zip` on Windows) of the release, checks it against the release's `SHA256SUMS` and
returns the `jaic` inside, which uses the standard library shipped beside it.
"""
from __future__ import annotations

import re
from pathlib import Path

from toolkit import github
from toolkit.download import cache_dir, fetch, pinned_archive

REPO = 'matteopolak/jacket'
TAG = re.compile(r'^v\d+\.\d+\.\d+$')


def latest() -> str:
    """The tag of the newest published release, such as `v0.45.0`."""
    return github.get(f'/repos/{REPO}/releases/latest')['tag_name']


def asset(platform: str) -> str:
    """The archive name of `platform`.

    >>> asset('linux-x64'), asset('windows-x64')
    ('jacket-linux-x64.tar.gz', 'jacket-windows-x64.zip')
    """
    return f"jacket-{platform}{'.zip' if platform.startswith('windows-') else '.tar.gz'}"


def digest(sums: str, name: str) -> str:
    """The SHA-256 that a `SHA256SUMS` file gives for `name`.

    >>> digest('ab12  jacket-linux-x64.tar.gz\\ncd34 *jacket-windows-x64.zip\\n', 'jacket-windows-x64.zip')
    'cd34'
    """
    for line in sums.splitlines():
        parts = line.split()
        if len(parts) == 2 and parts[1].lstrip('*') == name:
            return parts[0].lower()
    raise ValueError(f'SHA256SUMS of the release has no {name}')


def jaic(tag: str, platform: str) -> Path:
    """The `jaic` of release `tag` for `platform`, downloaded and verified once and kept in the download cache."""
    if not TAG.match(tag):
        raise ValueError(f'{tag!r} is not a release tag such as v0.45.0')
    base = f'https://github.com/{REPO}/releases/download/{tag}'
    name = asset(platform)
    sha = digest(fetch(f'{base}/SHA256SUMS').decode(), name)
    folder = cache_dir() / 'bench-releases' / tag
    root = pinned_archive(f'{base}/{name}', sha, f'jacket-{platform}', folder / platform, cache=folder / name)
    binary = root / ('jaic.exe' if platform.startswith('windows-') else 'jaic')
    if not binary.is_file():
        raise ValueError(f'the {tag} archive for {platform} has no {binary.name}')
    return binary
