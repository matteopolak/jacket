# C library bindings

The stdlib modules that bind a C library (lz4, xxHash, the stb libraries, meshoptimizer, MojoShader) have a `declarations.jai` that `stdlib/Bindings_Generator` writes from the library's public headers. The headers come from pinned, hash-checked sources:

- A library the release builds is pinned in `tools/native/native-libs.json`, so its bindings describe the same version that ships ([native libraries](native-libs.md)).
- An SDK the system provides is pinned in `tools/native_bindings/dependencies.json`.

Each generated file starts with the pins it came from. Edit the generator, never the file.

## Regenerating

```sh
just build --release
PYTHONPATH=tools python3 tools/bindings/native/generate.py                    # every module
PYTHONPATH=tools python3 tools/bindings/native/generate.py --module lz4        # one
PYTHONPATH=tools python3 tools/bindings/native/generate.py --check             # exit 1 when a file is stale
```

The first run downloads the pinned sources into `.work/bindings/`. The generator is built with the release `jaic` (`--jaic` picks another) for each system it generates for and needs libclang and the generator's helper library, built once with:

```sh
cd tools && PYTHONPATH=. python3 developer_checks/build_generator_platform.py
```

The output is formatted with the checkout's `jaifmt` (`--formatter` picks another).

`declarations.jai` is generated from the host's C headers and serves every system but Windows. A module whose types change on Windows, where `long` is 32 bits, also gets `declarations/windows.jai`, generated against the MinGW-w64 C headers; its `module.jai` loads the one for the target. Those modules are listed in `WINDOWS` in `generate.py`, and generating them needs `x86_64-w64-mingw32-gcc` on `PATH`.

A module that exists only on Windows, such as the Direct3D ones, gets one `declarations.jai` generated the same way, from the MinGW-w64 headers pinned as `mingw_w64` in `tools/native_bindings/dependencies.json`. Its headers are parsed as C++ so the COM interfaces become structs with a virtual table. Those modules are listed in `WINDOWS_ONLY` in `generate.py`. An interface's identifier is written as a constant named `<interface>_UUID`, read from the header's `__CRT_UUID_DECL`.

`Vulkan` is generated from the `vulkan_headers` pin, with `VK_USE_PLATFORM_WIN32_KHR` defined for the Windows file, and `Curl` from the `curl` pin. A module's `enum_prefixes` names the prefix of an enum's values when the header's own last value, such as `CURL_LAST`, hides it.

`ImGui` is generated from `imgui.h` as C++. Its `ImGui` namespace is written at file scope, functions bind to their mangled symbols (MSVC's in `declarations/windows.jai`, parsed with the MSVC target), and each `ImGuiX_` enum replaces the `ImGuiX` integer typedef next to it, so a `Cond` argument takes `.Always`. A declaration the generator cannot write is skipped with a warning that names it; the list printed by `generate.py` is the set of ImGui functions without a binding.

`GL` is generated from libglvnd's `gl.h` with the registry's `glext.h`, `wglext.h` and `glxext.h`. `tools/bindings/native/gl_procedures.py` moves the procedures into the `GL_Procedures` struct and adds a `bool` for each version and extension; a procedure with no `PFN...PROC` type is linked, the rest are loaded by `gl_load`. `CORE_EXTENSIONS` in that file lists the extensions the default struct carries; `ENABLE_ALL_EXTENSIONS` adds all of them. Only `GetProcAddressFunction` and the per-platform lookup are written by hand, in `stdlib/GL/wrappers.jai`.

`Windows` is generated from the MinGW-w64 headers for Windows only. Everything a set of whole headers declares is written, with no list of names: the module's `bound_paths` names the headers (`winuser.h`, `wingdi.h`, `winbase.h`, `winnt.h`, `processthreadsapi.h`, `fileapi.h`, `shellapi.h`, `dwmapi.h`, `xinput.h`, `mmsystem.h` and the rest of the Windows API headers), and `bind_referenced_types` writes the types they name from any other header. `generate.py` reads each function's DLL from the import definitions in the pinned C runtime (`mingw-w64-crt/lib-common/*.def`) and declares one library constant per DLL; a name two DLLs export belongs to the first of `WINDOWS_DLL_ORDER`, then to the DLLs in alphabetical order. A module's `typedef_overrides` declares a typedef as a type of the same size: `GL` writes `GLboolean` as `bool` and keeps `GLsizei` unsigned. `stdlib/Windows/helpers.jai` holds what the headers cannot give: the cursor identifiers such as `IDC_ARROW`, the COM base `IUnknown` the hand-written COM modules build on, and a few C runtime functions.

`Windows` sets `typed_enums`: a C enum is an enum, so `SetInformationJobObject(job, .ExtendedLimitInformation, ...)` reads as it does in C programs, and each value is also visible in the module under its C name (`JobObjectExtendedLimitInformation`). A module's `enum_prefixes` names the prefix a value loses as a member of its enum; it is left for the enums whose members C programs write in full.

The MinGW-w64 headers carry no `_opt_` annotations, so the optional parameters of the `Windows` functions come from Microsoft's win32metadata, pinned as `win32metadata` in `tools/native_bindings/dependencies.json`. `generate.py` reads the `Optional` flag of each parameter from the release's `Windows.Win32.winmd` with `tools/bindings/native/winmd.py` and hands the generator the names (`optional_argument_file`). A pointer parameter the metadata marks optional gets the default `= null`, as in `ReadFile(file, buffer, size, read, overlapped = null)` and `CreateFileW(path, access, share, creation = CREATE_NEW)`, where the security attributes are left out. A name the metadata does not declare, or whose parameter names differ from the header's, keeps all its parameters required.

Public code calls some `Windows` parameters by other names than the header's and leaves out arguments the metadata does not mark optional, as in `CreateFileW(path, access, share_mode = 0, creation = OPEN_EXISTING)`. `tools/bindings/native/windows-parameters.json` lists those: for a function and its header parameter, the `name` the parameter is written as and the `default` it takes when a call leaves it out. Every entry cites the public Jai code that uses the name or leaves the argument out, as `owner/repository, path:line`, and `windows_parameters.py` rejects an entry without one. Add an entry only for a name or an omission seen in public code, and give a `default` only where the metadata marks nothing optional. `generate.py` writes the table for the generator, which applies it in one place (`adjust_parameters` in `generate.jai`).

`SDL`, `X11` and `macOS` set `c_enums`: an enum is its integer type and each value an untyped integer constant with its C name, so flags or'd together pass where C takes an integer. `X11` binds its `glX` functions to the `GLX` library with `prefix_libraries`. The function-like macros that the headers define, such as `DefaultScreen`, are written as procedures by `tools/bindings/native/function_macros.py`: its table gives each macro the types of its parameters and result and the body is translated from the header. The same file writes the `static inline` functions of the `Metal` headers (`MTLOriginMake`) as `inline` procedures, reading their types from the header's own text. `SDL_SysWMinfo` and `SDL_SysWMmsg`, whose members depend on the windowing system, are generated once per system as the `SDL_syswm` module's `stdlib/SDL/declarations/syswm-macos.jai`, `syswm-linux.jai` and `syswm-windows.jai`.

`macOS` and `Metal` are read from the macOS SDK that `xcrun --show-sdk-path` names, so only a Mac generates them; the other systems skip them. A module sets `host_sdk` to pass the SDK as `-isysroot` and name its headers `@sdk/...`, and `bound_paths` to bind the headers under a framework folder although they are system headers. `macOS` keeps `c_enums`, so a constant such as `kCFStringEncodingUTF8` is in the module itself.

`POSIX` on macOS is generated from the SDK's `usr/include` headers into `stdlib/POSIX/declarations/macos-arm64.jai` and `macos-x64.jai`, one run for each CPU. A record that shares its name with a function is written as `stat_t`, `sigaction_t` or `wait_t` (the module's `renames`), the standard streams are `stdin`, `stdout` and `stderr`, and the bit-field accessors of `wait_t` are not written. The socket functions stay with `Socket` (a module's `omit_paths`), and `stdlib/POSIX/helpers.jai` declares `kevent64` with `Kevent64` events whose filter and flags are enums, and `pipe` taking a `*[2] s32`. The C library functions that `Basic` and `Math` already define, such as `free` and `memcpy`, are omitted.

`POSIX` on Linux is generated from a Debian sysroot: the pin `debian_sysroot` in `tools/native_bindings/dependencies.json` records the `libc6-dev` and `linux-libc-dev` packages of each CPU with their download addresses and sha256, and the generator downloads and unpacks them under the folder `JACKET_BINDINGS_SDK` names (the multiarch include folder is merged into `usr/include`). One run for each CPU writes `stdlib/POSIX/declarations/linux-x64.jai`, `linux-x86.jai`, `linux-arm.jai`, `linux-arm64.jai`, `linux-powerpc64.jai` and `linux-s390x.jai`; `declarations.jai` loads the one for the target. The headers are the macOS set plus the Linux-only ones, read with `_GNU_SOURCE`, and the 32-bit CPUs with 64-bit file offsets and times. The union of `sigaction_t` is `__sigaction_handler`, and `clockid_t` is an `s32` with `CLOCK_` constants. A module's `omit_functions` leaves out functions only, so a record of the same name is still written. `POSIX` on Android is generated the same way from the sysroot of the Android NDK (pin `android_ndk`, release r27c): the generator unpacks only the sysroot's `usr/include` and the native app glue, merges the folder of the target's headers into `usr/include`, and writes `declarations/android-arm64.jai` and `android-x64.jai` for the lowest supported API level (21). The C library's math functions that `Math` defines are omitted.

`Android`, `Android/AAudio` and `Android/EGL` are generated from the same NDK sysroot, for arm64, with the native app glue header as the first header of `Android`. `Android` covers the `android/*`, `camera/*` and `media/*` headers, `Android/AAudio` the `aaudio/` headers and `Android/EGL` the `EGL/` and `KHR/` headers. The module's own `glue.jai` names the glue's callback types and, when the program links the C glue, its three `android_app_*` command functions. `Android/EGL/handles.jai` defines the `EGL_NO_*` handles, which the header spells with a function-like macro that the generator does not expand.

`internal/bindings/rpmalloc-sdk` is generated from the pinned `rpmalloc.h`, read with `RPMALLOC_FIRST_CLASS_HEAPS` and `RPMALLOC_CONFIGURABLE` set as the SDK is built. `generate.py` writes the records and constants once and binds each function once per built profile in `tools/native_bindings/ci-rpmalloc-profiles.json`, to that profile's library and symbol name. `rpmalloc_set_main_thread` is bound beside them, because `rpmalloc.c` exports it and the header does not declare it.

`Linux` is generated from the `linux/input.h` and `linux/io_uring.h` headers of the `debian_sysroot` pin, read for x64, which stands for every CPU: the records and constants of the kernel interface agree on all of them. The `epoll`, `inotify` and `statx` declarations are POSIX's. `Linux/wrappers.jai` adds the typed `epoll_ctl`, `inotify_init` and the io_uring system calls, using the system call numbers POSIX declares for the CPU. A macro that is the complement of one integer literal, such as `(~0U)`, is written as the value of its C type, because an untyped Jai constant has no width.

`Gamepad`'s `evdev.jai` is generated from `libevdev.h` and `libevdev-uinput.h` of the `libevdev` pin (the release archive of libevdev 1.13.4), read against the same Linux headers. It imports `Linux` for `input_event` and `input_absinfo`. The enums keep their C names and the names without the `LIBEVDEV_` prefix.

`dxc_compiler` is generated from `dxcapi.h` of the `dxc-sdk` pin, read as C++ for Windows against the MinGW-w64 headers. `generate.py` adds what the generator does not read: the `<interface>_UID` constant of each `CROSS_PLATFORM_UUIDOF` and the `CLSID_` constants, as `GUID` values. `DXC_Compile`, `Dxc_Shader_Compiler_Args` and `Shader_Type` are in `wrappers.jai`.

`Metal` is read as Objective-C (`objective_c`). Each class and protocol is a struct holding its methods, with a superclass or protocol first as `using #as`. An instance method takes the receiver as `self`; a class method is sent to the class named by its struct. Each method sends its selector through the runtime, which it registers on the call, and is named by its selector with `_` for each `:`, as in `newBufferWithLength_options`. `wrappers.jai` holds `init_metal` and the `MTL*Make` constructors; the Foundation types are in `Objective_C`.

A macro whose value is written through a function-like macro, such as `VK_API_VERSION_1_0`, is bound only when the options set `bind_function_like_macro_uses`. `tools/bindings/native/generate.jai` sets it, so the stdlib bindings contain these constants; a program that writes such a constant itself leaves it off.

The POSIX modules write the related `#define` constants of the socket and network headers as enums too (the module's `infer_macro_enums` names the headers). Macros are related when their names share the part up to the first `_` (`AI_PASSIVE`, `AI_CANONNAME`) and at least three of them have integer values; the group is an `enum_flags` named for the prefix (`AI`) when its values are bits to combine, and an `enum` otherwise. Each macro is still declared as a constant under its C name. A C enum whose values are bits is also written as `enum_flags` (`bit_enums_are_flags`), as `MSG` is on Linux. `Socket` shares these enums, `tcphdr` and `tcp_info` with `POSIX`; its `addrinfo` keeps `AI`, `SOCK` and `IPPROTO` as the types of its flag, socket type and protocol fields, which the header spells `int`.

`nvidia_aftermath` is generated from the NVIDIA Nsight Aftermath SDK, which is behind an NVIDIA login. The pin `nsight_aftermath` in `tools/native_bindings/dependencies.json` records each archive's download address and sha256, but the generator never downloads it. Download one archive and pass it, or the folder it unpacks to, with `--aftermath-sdk`; the module is skipped without it. The headers are the same in every archive, so any one serves. `declarations/windows.jai` is read with the Direct3D 11, Direct3D 12 and Vulkan headers first, and `declarations.jai` with the Vulkan ones; the SDK's own headers and libraries are not committed. A module's `forced_includes` and `windows_forced_includes` name such headers.

## Adding a module

1. Pin the source in one of the two manifests.
2. Add the module and its pins to `MODULES` in `tools/bindings/native/generate.py`.
3. Add the module's headers, defines, library and any omitted names to `MODULES` in `tools/bindings/native/generate.jai`. A header path starts with its pin's name, as in `lz4/lib/lz4.h`.
4. Run the generator and add a test that calls the library.

Macros defined on the command line (`defines`) select what the headers declare; they are not bound. A static function or variable in a header is left out, since nothing exports it.
