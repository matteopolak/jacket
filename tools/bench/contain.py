"""Runs a command inside an existing AppContainer (Windows), as `sandbox-exec` does on macOS.

    python -I contain.py CONTAINER_NAME CAPABILITY_SIDS PROGRAM [ARGUMENT...]

The command gets this process's standard streams and folder, and its environment without the
caller's credentials; this process exits with the command's status. It runs in a Job Object that dies with this process, so killing the launcher kills
the command and everything it started. `bench.sandbox.Sandbox.wrap` writes the line; the container
and its folder grants belong to the process that made it.
"""
from __future__ import annotations

import math
import os
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench import winapi, winjob, winsandbox
from bench.sandbox import without_credentials


def exit_status(code: int) -> int:
    """A process's exit status as `os._exit` takes it: a signed 32-bit number with the same bits."""
    return code - (1 << 32) if code >= 1 << 31 else code


def main(arguments: list[str]) -> int:
    name, capabilities, command = arguments[0], [s for s in arguments[1].split(',') if s], arguments[2:]
    with open(os.devnull, 'rb') as empty, open(os.devnull, 'wb') as discard:
        streams = [stream if stream is not None else spare
                   for stream, spare in ((sys.stdin, empty), (sys.stdout, discard), (sys.stderr, discard))]
        security = winapi.security_capabilities(winsandbox.container_sid_of(name), capabilities)
        return winjob.run(command, None, without_credentials(os.environ), *streams, math.inf, security).returncode


if __name__ == '__main__':
    os._exit(exit_status(main(sys.argv[1:])))
