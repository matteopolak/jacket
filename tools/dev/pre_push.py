#!/usr/bin/env python3
"""The git pre-push hook (.githooks/pre-push), with git's ref lines on stdin.

When the pushed commits add or change a `uses:` line that names another repository's action, the pins are checked
(tools/ci/check_action_pins.py). Then each pushed commit that changes Rust or the stdlib must have passed
`python3 tools/dev/pre_push_clippy.py check`; the hook never runs cargo.

`JAI_HOOK_SKIP="actions clippy"` (either word) skips a part, `git push --no-verify` the whole hook.
"""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
import pre_push_clippy  # noqa: E402
from toolkit.repo import ROOT  # noqa: E402


def check_actions(lines: list[str]) -> int:
    """Pins are checked only when a pushed commit changes one; CI checks them all on every push."""
    if not pre_push_clippy.touches_actions(lines):
        return 0
    status = subprocess.run([sys.executable, str(ROOT / "tools/ci/check_action_pins.py"), "--verified-on",
                             "origin/main", "--verified-on", "origin/next"], cwd=ROOT).returncode
    if status in (0, 2):  # 2: updates are available, which never blocks a push
        return 0
    print("pre-push: action pins failed; fix them, or skip with JAI_HOOK_SKIP=actions or git push --no-verify",
          file=sys.stderr)
    return 1


def main() -> int:
    skip = os.environ.get("JAI_HOOK_SKIP", "").split()
    lines = sys.stdin.read().splitlines()
    status = 0
    if "actions" not in skip:
        status = check_actions(lines)
    if "clippy" not in skip:
        status = pre_push_clippy.hook(lambda: lines) or status
    return status


if __name__ == "__main__":
    sys.exit(main())
