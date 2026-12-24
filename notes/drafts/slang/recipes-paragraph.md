Paragraph for `docs/tools/recipes.md`, among the module notes under the table of systems (after Basis Universal's).
It describes the recipe as it works once the changes in NOTES.md are made.

Slang's module is the compiler and its reflection, bound from `slang.h`, as the project publishes it. A program calls an interface's methods as `IGlobalSession_createSession(global, *description, *session)`, sets each `structureSize` itself, and reads reflection with the `spReflection_` functions, since the C++ reflection classes are inline. The published libraries are shared ones: the compiler and `slang-glslang`, which optimizes and validates SPIR-V and reads GLSL. `slang-llvm` is left out, so the CPU targets that need it do not work, and neither do DXIL and Metal libraries without the DXC or Metal compiler installed. On Linux it needs the C++ library of GCC 11 or newer, and on arm64 glibc 2.34. In MB, each version downloads 16 of source and, for the target:

| Target | Archive, compressed | Unpacked | The two libraries |
| --- | --- | --- | --- |
| linux-x64 | 30 | 106 | 46 |
| linux-arm64 | 28 | 99 | 41 |
| macos-arm64 | 64 | 205 | 40 |
| macos-x64 | 28 | 101 | 43 |
| windows-x64 | 61 | 179 | 34 |

The module holds the compiler twice on disk, as `lib` + `slang` and under its own name, unless the two are one file.
