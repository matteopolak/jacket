"""The platforms the tools build for: their `<os>-<cpu>` names and the compiler target each one means."""

__all__ = [
    "DESKTOP_POSIX",
    "LINUX_CROSS_PREFIXES",
    "MINGW_PREFIXES",
    "PLATFORMS",
    "TRIPLES",
    "WINDOWS",
    "WASM_TARGETS",
    "WINDOWS_TRIPLES",
]

# Each platform's Clang/LLVM target. A tool that needs a minimum OS version spells it on top of this.
TRIPLES = {
    "macos-x64": "x86_64-apple-macos",
    "macos-arm64": "arm64-apple-macos",
    "linux-x64": "x86_64-unknown-linux-gnu",
    "linux-arm64": "aarch64-unknown-linux-gnu",
    "windows-x64": "x86_64-pc-windows-msvc",
    "windows-arm64": "aarch64-pc-windows-msvc",
}
PLATFORMS = tuple(TRIPLES)
WINDOWS = tuple(name for name in PLATFORMS if name.startswith("windows-"))
DESKTOP_POSIX = tuple(name for name in PLATFORMS if name not in WINDOWS)
WINDOWS_TRIPLES = {name: TRIPLES[name] for name in WINDOWS}
# The tool prefix of each MinGW cross platform (`windows-<cpu>-mingw`, built on Linux or macOS).
MINGW_PREFIXES = {
    "windows-x64-mingw": "x86_64-w64-mingw32",
    "windows-arm64-mingw": "aarch64-w64-mingw32",
}
# The GNU tool prefix of each Linux CPU that is only built for (`jaic -target`), by the platform
# folder name `jaic` looks in. These get static archives only, from a cross compiler such as
# Debian's `gcc-s390x-linux-gnu`.
LINUX_CROSS_PREFIXES = {
    "linux-x86": "i686-linux-gnu",
    "linux-arm": "arm-linux-gnueabihf",
    "linux-s390x": "s390x-linux-gnu",
    "linux-ppc64": "powerpc64-linux-gnu",
}
# The Clang target of each WebAssembly platform, one folder per memory width (`jaic -target
# wasm32-...` or `wasm64-...`). These get static archives only, built with the pinned LLVM.
WASM_TARGETS = {
    "wasm-wasm32": "wasm32",
    "wasm-wasm64": "wasm64",
}
