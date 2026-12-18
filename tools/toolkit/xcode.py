"""The Xcode the macOS bindings are generated with (docs/maintainers/tools/native-bindings.md).

    pinned()                the `xcode` version of `.github/pins.json`, its one home
    developer_dir(version)  where the runners install that Xcode (`DEVELOPER_DIR`)
    sdk_version(sdk)        the version of the macOS SDK folder `sdk`
    require_sdk(sdk, want)  exits with the Xcode to select when `sdk` is not the SDK version `want`

Standard library only.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

from toolkit.repo import ROOT

PINS = ROOT / ".github" / "pins.json"


def pinned() -> str:
    """The pinned Xcode version.

    >>> pinned().count('.') >= 1
    True
    """
    return json.loads(PINS.read_text())["xcode"]


def developer_dir(version: str) -> str:
    """Where the macOS runner images install Xcode `version`.

    >>> developer_dir('16.4')
    '/Applications/Xcode_16.4.app/Contents/Developer'
    """
    return f"/Applications/Xcode_{version}.app/Contents/Developer"


def sdk_version(sdk: str) -> str | None:
    """The `Version` of the SDK folder `sdk`, or None when it has no SDKSettings.json."""
    try:
        return json.loads((Path(sdk) / "SDKSettings.json").read_text())["Version"]
    except (OSError, KeyError, ValueError):
        return None


def require_sdk(sdk: str, want: str) -> None:
    """Exit unless `sdk` is the macOS SDK `want`, naming the pinned Xcode that ships it. Never falls back to another SDK."""
    found = sdk_version(sdk)
    if found == want:
        return
    version = pinned()
    sys.exit(
        f"the macOS bindings are generated from the SDK of Xcode {version} (macOS SDK {want}), but {sdk} is "
        f"{'SDK ' + found if found else 'not a macOS SDK'}. Select it with "
        f"`export DEVELOPER_DIR={developer_dir(version)}` (unset SDKROOT), or take the bindings from the "
        "`bindings-macos` CI job (docs/maintainers/tools/native-bindings.md)."
    )
