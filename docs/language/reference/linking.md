# Linking and libraries

Linking, static and dynamic libraries and the C runtime.

## Linking

The compiler performs linking itself but still needs interfaces to external libraries. It can be told not to link using `#no_link`, which leaves the linking step to the program. In principle, a program that makes no C calls would not require the linker at compile time, but this path is not implemented. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 4:34:41] [@jblow-stream-2021-10-05-compiler-go-brrrrrrrr, 3:25:10] [@jblow-stream-2021-11-16-perf, 2:28:01]

### Executable form

By default the compiler produces a dynamic executable. It can also produce statically linked executables. [@valigo-2025-02-27-opengl-loader-library-jai-from-scratch, 0:40:10] [@valigo-2025-02-27-opengl-loader-library-jai-from-scratch, 0:41:40]

## Libraries

Libraries and DLLs can be produced by the compiler, and a Jai library may be invoked from C code. A program can load dynamic link libraries while it runs. [@reddit-2019-07-27-compiler-progress-report-july-2019-ev5dseo] [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 2:23:09]

### Compile-time library use

While compiling, the compiler can load a DLL, invoke one of its functions, and use the returned value to initialize a constant. Invoking a library routine during compilation requires dynamic and static builds of that library. [@tsoding-daily-2026-04-04-raylib-from-jai, 2:10:32] [@tsoding-daily-2026-04-04-raylib-from-jai, 0:28:40]

### Unshared libraries

Each unshared library has its own state and its own procedures, and the compiler is aware of them. The compiler rejects, at compile time, a struct that is incompatible with an unshared library procedure. [@jblow-2017-01-22-demo-renamers-static-if, 1:08:04] [@jblow-2017-01-22-demo-renamers-static-if, 1:08:00]

## Custom link commands

A custom link command takes over from the default linking and fully controls the link step. An external metaprogram is required to use one. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 0:38:41] [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 0:40:04]

When no custom link command is given, default linking is used, and the compiler has no knowledge of where Visual Studio library folders are located. With a custom link command providing the linking, programs compile without needing Visual Studio folders. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:10:10] [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:10:03]

A custom link step can place binary data into a chosen section, after which the program can look up the symbol at runtime. The compiler provides no means for a user program to signal that its custom link commands are done. [@jblow-stream-modern-c, 4:36:25] [@jblow-stream-2019-01-29-short-pre-workday-livestream-custom-link, 0:35:51]
