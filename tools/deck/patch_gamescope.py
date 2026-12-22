"""Lets gamescope's headless backend run on a software Vulkan driver, which has no DRM node: no DRM
device is required, and no image is exported to a display that does not exist. Run by
device.Dockerfile on gamescope's `src/rendervulkan.cpp`; fails when the source no longer has what it
changes."""

import sys
from pathlib import Path

CHANGES = [
    ('\t{\n\t\tvk_log.errorf( "physical device doesn\'t support VK_EXT_physical_device_drm" );\n\t\treturn false;\n\t}\n', ""),
    ("\tif ( flags.bFlippable == true )\n\t{\n\t\tflags.bExportable = true;\n\t}\n",
     "\tif ( g_device.drmRenderFd() < 0 )\n\t\tflags.bFlippable = false;\n\n"
     "\tif ( flags.bFlippable == true )\n\t{\n\t\tflags.bExportable = true;\n\t}\n"),
]


def patch(source):
    for old, new in CHANGES:
        if source.count(old) != 1:
            raise SystemExit(f"patch_gamescope: expected once in the source: {old!r}")
        source = source.replace(old, new)
    return source


if __name__ == "__main__":
    path = Path(sys.argv[1])
    path.write_text(patch(path.read_text(encoding="utf-8")), encoding="utf-8")
