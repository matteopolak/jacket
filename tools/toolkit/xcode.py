"""The Xcode the macOS bindings are generated with (docs/maintainers/tools/native-bindings.md).

    pinned()                the `xcode` version of `.github/pins.json`, its one home
    developer_dir(version)  where the runners install that Xcode (`DEVELOPER_DIR`)
    sdk_version(sdk)        the version of the macOS SDK folder `sdk`
    require_sdk(sdk, want)  exits with the Xcode to select when `sdk` is not the SDK version `want`
    headers_digest(sdk)     a sha256 over every header the bindings generator can read in the SDK folder `sdk`
    require_sdk_hash(sdk, want)  exits unless that digest is `want`

`cd tools && python3 -m toolkit.xcode digest [SDK]` prints the digest of an SDK (default: the one `xcrun` selects), which is
how `host.macos_sdk.headers_sha256` in tools/bindings/sources.json is set.

Standard library only.
"""

from __future__ import annotations

import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

PINS = ROOT / ".github" / "pins.json"


def pinned() -> str:
    """The pinned Xcode version.

    >>> pinned().count('.') >= 1
    True
    """
    return json.loads(PINS.read_text(encoding="utf-8"))["xcode"]


def developer_dir(version: str) -> str:
    """Where the macOS runner images install Xcode `version`.

    >>> developer_dir('16.4')
    '/Applications/Xcode_16.4.app/Contents/Developer'
    """
    return f"/Applications/Xcode_{version}.app/Contents/Developer"


def sdk_version(sdk: str) -> str | None:
    """The `Version` of the SDK folder `sdk`, or None when it has no SDKSettings.json."""
    try:
        return json.loads((Path(sdk) / "SDKSettings.json").read_text(encoding="utf-8"))["Version"]
    except (OSError, KeyError, ValueError):
        return None


def require_sdk(sdk: str, want: str, pin: str = "macos_sdk") -> None:
    """Exit unless `sdk` is the SDK `want` (the `host.<pin>` of tools/bindings/sources.json), naming the pinned Xcode that ships it.
    Never falls back to another SDK."""
    found = sdk_version(sdk)
    if found == want:
        return
    version = pinned()
    sys.exit(
        f"the macOS bindings are generated from the SDK of Xcode {version} (`host.{pin}` {want}), but {sdk} is "
        f"{'SDK ' + found if found else 'not a ' + ('macOS' if pin == 'macos_sdk' else 'iOS') + ' SDK'}. Select it with "
        f"`export DEVELOPER_DIR={developer_dir(version)}` (unset SDKROOT), or take the bindings from the "
        "`bindings-macos` CI job (docs/maintainers/tools/native-bindings.md)."
    )


def headers_digest(sdk) -> str:
    """The sha256 of the SDK's headers: each path below `usr/include` and below a framework's `Headers` folder (also
    those of the frameworks nested in one), with the bytes of the file or the target of a link, and `SDKSettings.json`.
    Nothing else of the SDK changes what the bindings generator writes, so an SDK that has these files is the same one
    whatever else it holds."""
    sdk = Path(sdk)
    roots = [sdk / "usr/include", sdk / "System/Library/Frameworks"]
    digest = hashlib.sha256()

    def add(path: Path) -> None:
        name = path.relative_to(sdk).as_posix().encode()
        content = os.readlink(path).encode() if path.is_symlink() else path.read_bytes()
        digest.update(len(name).to_bytes(4, "big") + name + len(content).to_bytes(8, "big") + content)

    settings = sdk / "SDKSettings.json"
    if settings.is_file():
        add(settings)
    def walk(folder: Path, headers: bool) -> None:
        for entry in sorted(os.scandir(folder), key=lambda entry: entry.name):
            path = Path(entry.path)
            if entry.is_symlink() or entry.is_file():
                # Outside a `Headers` folder only the links on the way to one count (`Headers`, `Current`).
                if headers or entry.name in ("Headers", "Current"):
                    add(path)
            elif headers or entry.name in ("Headers", "Versions", "Frameworks") or entry.name.endswith(".framework") \
                    or folder.name == "Versions":
                walk(path, headers or entry.name == "Headers")

    for root in roots:
        if root.is_dir():
            # Everything below `usr/include` is a header; a framework is walked only down to its `Headers` folders.
            walk(root, root.name == "include")
    return digest.hexdigest()


def require_sdk_hash(sdk, want: str, pin: str = "macos_sdk") -> None:
    """Exit unless the headers of `sdk` have the digest `want`, which pins the SDK's contents and not only its version."""
    found = headers_digest(sdk)
    if found != want:
        sys.exit(
            f"the headers of {sdk} have the digest {found}, but `host.{pin}.headers_sha256` in "
            f"tools/bindings/sources.json pins {want}. The macOS bindings are generated from the SDK of Xcode "
            f"{pinned()}; take them from the `bindings-macos` CI job (docs/maintainers/tools/native-bindings.md)."
        )


if __name__ == "__main__":
    if len(sys.argv) >= 2 and sys.argv[1] == "digest":
        folder = sys.argv[2] if len(sys.argv) > 2 else subprocess.run(
            ["xcrun", "--show-sdk-path"], capture_output=True, text=True, check=True, encoding="utf-8").stdout.strip()
        print(headers_digest(folder))
    else:
        sys.exit("usage: xcode.py digest [SDK]")
