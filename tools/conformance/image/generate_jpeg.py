#!/usr/bin/env python3
"""Writes the Image tests' JPEG fixtures to `target/image-conformance/jpeg/`.

Builds libjpeg-turbo's `cjpeg` and `djpeg` from the commit pinned in tools/test-data.toml (3.x: the 12-bit, lossless and
arithmetic samples need it), then runs jpeg/make_fixtures.sh: small pictures encoded with cjpeg, each with djpeg's decode
beside it as the expected pixels. `jacket test` runs this before it builds the JPEG tests. It needs git, cmake, a C
compiler and python3; a nasm install makes the build faster but changes no output.

    python3 tools/conformance/image/generate_jpeg.py
"""
import os
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir
from toolkit import test_data

HERE = Path(__file__).resolve().parent
HINTS = {
    "git": "apt install git | brew install git",
    "cmake": "apt install cmake | brew install cmake",
    "cc": "apt install build-essential | xcode-select --install",
    "sh": "a POSIX shell",
    "python3": "apt install python3",
}


def require(*tools):
    for tool in tools:
        if shutil.which(tool) is None:
            sys.exit(f"generate_jpeg.py: `{tool}` is not installed, and the JPEG tests build libjpeg-turbo's cjpeg and djpeg "
                     f"to make their fixtures. Install it ({HINTS[tool]}), then run again.")


# The suffix of a program the build writes: Windows adds `.exe` to `cjpeg-static`.
EXE = ".exe" if os.name == "nt" else ""


def built_program(build, name, suffix=EXE):
    """The program `name` that cmake wrote into `build` (a multi-configuration generator puts it in `Release`)."""
    for folder in (build, build / "Release"):
        found = folder / f"{name}{suffix}"
        if found.is_file():
            return found
    sys.exit(f"generate_jpeg.py: the build in {build} wrote no `{name}{suffix}`.")


def run(command, **kwargs):
    subprocess.run([str(part) for part in command], check=True, **kwargs)


def fetch(work=None):
    """Fetches libjpeg-turbo at the pinned commit into `work/src` (by default the build folder under `target/`).

    Example: `python3 tools/conformance/fetch.py libjpeg-turbo`.
    """
    work = work or output_dir("image-conformance", "libjpeg-turbo-build")
    pin = test_data.source("libjpeg-turbo")
    checkout = work / "src"
    head = ""
    if (checkout / ".git").exists():
        head = subprocess.run(["git", "-C", checkout, "rev-parse", "HEAD"], text=True, capture_output=True, encoding="utf-8").stdout.strip()
    if head != pin.commit:
        checkout.mkdir(parents=True, exist_ok=True)
        run(["git", "init", "-q", checkout])
        try:
            run(["git", "-C", checkout, "fetch", "-q", "--depth", "1", f"https://github.com/{pin.repo}", pin.commit])
        except subprocess.CalledProcessError:
            sys.exit(f"generate_jpeg.py: could not fetch libjpeg-turbo {pin.tag} from github.com/{pin.repo} "
                     "(the build needs network access to github.com).")
        run(["git", "-C", checkout, "checkout", "-q", "FETCH_HEAD"])
    return checkout


def build_tools(work):
    """Builds cjpeg and djpeg at the pinned commit and returns the folder holding them."""
    checkout = fetch(work)
    build = work / "build"
    generator = ["-G", "Ninja"] if shutil.which("ninja") else []
    run(["cmake", "-S", checkout, "-B", build, *generator, "-DCMAKE_BUILD_TYPE=Release", "-DENABLE_SHARED=OFF",
         "-DWITH_TURBOJPEG=OFF", "-DWITH_JAVA=OFF"], stdout=subprocess.DEVNULL)
    run(["cmake", "--build", build, "--target", "cjpeg-static", "djpeg-static", "--parallel"], stdout=subprocess.DEVNULL)
    bin = work / "bin"
    bin.mkdir(exist_ok=True)
    for name in ("cjpeg", "djpeg"):
        built = built_program(build, f"{name}-static")
        link = bin / f"{name}{EXE}"
        link.unlink(missing_ok=True)
        if EXE:
            # Creating a symbolic link takes a privilege a Windows runner does not give.
            shutil.copy2(built, link)
        else:
            link.symlink_to(built)
    return bin


def main():
    require("git", "cmake", "cc", "sh", "python3")
    out = output_dir("image-conformance", "jpeg")
    bin = build_tools(output_dir("image-conformance", "libjpeg-turbo-build"))
    env = dict(os.environ, PATH=f"{bin}{os.pathsep}{os.environ['PATH']}")
    run(["sh", HERE / "jpeg" / "make_fixtures.sh", out], env=env)


if __name__ == "__main__":
    main()
