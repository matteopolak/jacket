#!/usr/bin/env python3
"""Check what the stdlib runner's rows cannot say: real devices and multichannel formats.

`stdlib_runtime.py` runs every Sound_Player case and accepts either outcome of a case that opens
a sound device ("opened" or "unavailable"). This script is for a host that must have a device:

* `--require-device` fails when any device case reports it could not open one;
* `--require-multichannel` also requires real logical 6- and 8-channel streams from the
  public-panning case, run in the interpreter and as `-O0` and `-O2` builds.

Without either flag it still runs the 6- and 8-channel variants and prints how many opened.
"""

import argparse
import os
from pathlib import Path
import tempfile
import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.process import run as toolkit_run
from toolkit.repo import ROOT
from repo_output import output_dir
from toolkit.cli import add_jaic_argument

TESTS = ROOT / "stdlib/Sound_Player/tests"
DEVICE_CASES = [
    "public-lifecycle",
    "streams",
    "compressed-stream",
    "entity-phase",
    "entity-lifecycle",
    "concurrent-render-stop",
    "concurrent-factories",
]
UNAVAILABLE = "native-device-unavailable\nok\n"


def run(command, env, cwd=ROOT):
    result = toolkit_run(
        command, check=False, capture=True, echo=False, cwd=cwd, env=env, timeout=120
    )
    if result.returncode or result.stderr:
        raise RuntimeError(
            f"{Path(str(command[0])).name} {command[1:3]}: exit {result.returncode}\n"
            f"{result.stderr[-800:]}"
        )
    return result.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    add_jaic_argument(parser)
    parser.add_argument(
        "--native-libs", type=Path, default=output_dir("audio-native")
    )
    parser.add_argument("--require-device", action="store_true")
    parser.add_argument("--require-multichannel", action="store_true")
    args = parser.parse_args()
    compiler = args.jaic.resolve(strict=True)
    env = dict(
        os.environ,
        JAIC_STDLIB=str(ROOT / "stdlib"),
        JAIC_NATIVE_LIBS=os.pathsep.join(
            [
                str(args.native_libs.resolve(strict=True)),
                *filter(None, [os.environ.get("JAIC_NATIVE_LIBS")]),
            ]
        ),
    )
    if args.require_device:
        for name in DEVICE_CASES:
            if run([compiler, TESTS / (name + ".jai"), "-interp"], env) == UNAVAILABLE:
                raise RuntimeError(
                    f"{name}: a sound device is required but none could be opened"
                )
            print(name + ": device opened", flush=True)
    panning = TESTS / "public-panning.jai"
    with tempfile.TemporaryDirectory(prefix="audio-output-") as scratch:
        for channels in (6, 8):
            channel_env = dict(env, JAI_AUDIO_CHANNELS=str(channels))
            opened = "ok\n"
            seen = [run([compiler, panning, "-interp"], channel_env)]
            for level in ("O0", "O2"):
                executable = (
                    Path(scratch)
                    / f"panning-{channels}-{level}{'.exe' if os.name == 'nt' else ''}"
                )
                run(
                    [compiler, panning, "-" + level, "-exe", executable],
                    channel_env,
                )
                seen.append(run([executable], channel_env, cwd=panning.parent))
            for output in seen:
                if output not in (opened, UNAVAILABLE):
                    raise RuntimeError(
                        f"{channels}-channel panning case printed {output!r}"
                    )
            count = seen.count(opened)
            if args.require_multichannel and count != len(seen):
                raise RuntimeError(
                    f"{channels}-channel format unavailable in {len(seen) - count} of "
                    f"{len(seen)} runs"
                )
            print(
                f"{channels}-channel panning case: {count} of {len(seen)} runs opened",
                flush=True,
            )


if __name__ == "__main__":
    main()
