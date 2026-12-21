#!/usr/bin/env python3
"""Install the Android SDK, NDK, emulator image and bundletool at the versions .github/pins.json pins.

    install_android_sdk.py [SDK_DIR]

SDK_DIR defaults to $ANDROID_HOME, then ~/android-sdk. The command-line tools, platform-tools, emulator and
bundletool are downloaded and checked against the SHA-256 in pins.json. `sdkmanager` then installs the
versioned packages (build-tools, platform, NDK, x86-64 system image), checking each one against Google's own
checksums. Linux x86-64 only: the pins hold that host's archives.

Afterwards the script prints the variables the build and the tests read (ANDROID_HOME, ANDROID_NDK_HOME,
BUNDLETOOL_JAR) and appends them to $GITHUB_ENV and the tool folders to $GITHUB_PATH when those are set.
It needs a JDK 17 or newer on PATH, which `sdkmanager` and bundletool run on.
"""

from __future__ import annotations

import os
import shutil
import stat
import subprocess
import sys
import zipfile
from pathlib import Path

sys.path.insert(
    1,
    str(
        next(
            p / "tools"
            for p in Path(__file__).resolve().parents
            if (p / "tools" / "toolkit").is_dir()
        )
    ),
)
from ci import pins
from toolkit.download import pinned
from toolkit.host import host_cpu, host_os, require_tool

REPOSITORY = "https://dl.google.com/android/repository"
BUNDLETOOL = "https://github.com/google/bundletool/releases/download/{version}/bundletool-all-{version}.jar"


def unzip(archive: Path, destination: Path) -> None:
    """Extract `archive` into `destination`, keeping the executable bits that zipfile drops."""
    destination.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(archive) as zf:
        zf.extractall(destination)
        for info in zf.infolist():
            mode = info.external_attr >> 16
            if mode & stat.S_IXUSR and not info.is_dir():
                target = destination / info.filename
                target.chmod(target.stat().st_mode | 0o111)


def replace_tree(archive: Path, root: str | None, destination: Path) -> None:
    """Make `destination` the folder `root` of `archive` (the archive's top level when `root` is None)."""
    scratch = destination.with_name(destination.name + ".unpack")
    shutil.rmtree(scratch, ignore_errors=True)
    unzip(archive, scratch)
    shutil.rmtree(destination, ignore_errors=True)
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.move(str(scratch / root) if root else str(scratch), destination)
    shutil.rmtree(scratch, ignore_errors=True)


PACKAGE_XML = """<?xml version="1.0" encoding="UTF-8"?>
<ns2:repository xmlns:ns2="http://schemas.android.com/repository/android/common/02" \
xmlns:ns5="http://schemas.android.com/repository/android/generic/02" \
xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <localPackage path="{path}" obsolete="false">
    <type-details xsi:type="ns5:genericDetailsType"/>
    <revision>
      <major>{major}</major>
      <minor>{minor}</minor>
      <micro>{micro}</micro>
    </revision>
    <display-name>{path}</display-name>
  </localPackage>
</ns2:repository>
"""


def register(folder: Path, package: str, revision: str) -> None:
    """Write the `package.xml` that makes `sdkmanager` and `avdmanager` see `folder` as `package` at `revision`.

    The archives hold no such file, and without it the tools call the folder missing and fetch their own copy.
    """
    major, minor, micro = (revision.split(".") + ["0", "0"])[:3]
    (folder / "package.xml").write_text(
        PACKAGE_XML.format(path=package, major=major, minor=minor, micro=micro), encoding="utf-8"
    )


def packages(manifest: dict[str, str]) -> list[str]:
    """The sdkmanager package ids the manifest pins."""
    api = manifest["android_platform"]
    return [
        f"build-tools;{manifest['android_build_tools']}",
        f"platforms;android-{api}",
        f"ndk;{manifest['android_ndk']}",
        f"system-images;android-{manifest['android_system_image']};default;x86_64",
    ]


def install(sdk: Path, manifest: dict[str, str]) -> dict[str, str]:
    if (host_os(), host_cpu()) != ("linux", "x64"):
        raise SystemExit(
            "the pinned Android tools are the Linux x86-64 archives; install the SDK by hand on this host"
        )
    require_tool(
        "java", "install a JDK 17 or newer (apt-get install openjdk-21-jdk-headless)"
    )
    require_tool("unzip", "install unzip (apt-get install unzip)")

    sdk.mkdir(parents=True, exist_ok=True)

    def fetch(
        pin: str,
        sha_pin: str,
        template: str,
        root: str,
        destination: Path,
        package: str | None = None,
    ) -> None:
        archive = template.format(
            v=manifest[pin], build=manifest["android_emulator_build"]
        )
        path = pinned(
            f"{REPOSITORY}/{archive}",
            manifest[sha_pin],
            f"android/{archive}",
            timeout=600,
        )
        replace_tree(path, root, destination)
        if package:
            register(destination, package, manifest[pin])
        print(f"{pin} {manifest[pin]}: {destination}", file=sys.stderr)

    fetch(
        "android_cmdline_tools",
        "android_cmdline_tools_sha256",
        "commandlinetools-linux-{v}_latest.zip",
        "cmdline-tools",
        sdk / "cmdline-tools" / "latest",
    )
    # sdkmanager cannot name a revision of these two. They go in first, registered, so it keeps them
    # rather than fetching the newest emulator for the system image.
    fetch(
        "android_platform_tools",
        "android_platform_tools_sha256",
        "platform-tools_r{v}-linux.zip",
        "platform-tools",
        sdk / "platform-tools",
        "platform-tools",
    )
    fetch(
        "android_emulator",
        "android_emulator_sha256",
        "emulator-linux_x64-{build}.zip",
        "emulator",
        sdk / "emulator",
        "emulator",
    )

    sdkmanager = sdk / "cmdline-tools" / "latest" / "bin" / "sdkmanager"
    environment = {**os.environ, "ANDROID_HOME": str(sdk)}
    licenses = subprocess.run(
        [str(sdkmanager), f"--sdk_root={sdk}", "--licenses"],
        input="y\n" * 100,
        text=True,
        env=environment,
        capture_output=True,
        check=False, encoding="utf-8",
    )
    if licenses.returncode != 0:
        raise SystemExit(
            f"sdkmanager --licenses failed:\n{licenses.stdout}{licenses.stderr}"
        )
    subprocess.run(
        [str(sdkmanager), f"--sdk_root={sdk}", *packages(manifest)],
        check=True,
        env=environment,
    )

    jar = sdk / "bundletool" / "bundletool.jar"
    url = BUNDLETOOL.format(version=manifest["bundletool"])
    jar.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(
        pinned(
            url,
            manifest["bundletool_sha256"],
            f"android/bundletool-{manifest['bundletool']}.jar",
            timeout=600,
        ),
        jar,
    )

    return {
        "ANDROID_HOME": str(sdk),
        "ANDROID_NDK_HOME": str(sdk / "ndk" / manifest["android_ndk"]),
        "BUNDLETOOL_JAR": str(jar),
    }


def main() -> int:
    argument = sys.argv[1] if len(sys.argv) > 1 else None
    sdk = Path(
        argument or os.environ.get("ANDROID_HOME") or Path.home() / "android-sdk"
    ).resolve()
    values = install(sdk, pins.load())
    for name, value in values.items():
        print(f"{name}={value}")
    if env_file := os.environ.get("GITHUB_ENV"):
        with open(env_file, "a", encoding="utf-8") as out:
            out.writelines(f"{name}={value}\n" for name, value in values.items())
    if path_file := os.environ.get("GITHUB_PATH"):
        with open(path_file, "a", encoding="utf-8") as out:
            out.writelines(
                f"{sdk / folder}\n"
                for folder in ("platform-tools", "emulator", "cmdline-tools/latest/bin")
            )
    return 0


if __name__ == "__main__":
    sys.exit(main())
