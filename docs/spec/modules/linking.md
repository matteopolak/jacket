# Linking and libraries

Linking, static and dynamic libraries and the C runtime.

## Linking

The compiler links the program itself, and calls into an external library need declarations of its procedures. To do the linking yourself, use a custom link command.[1][2][3]

### Executable form

By default the compiler produces a dynamically linked executable.[4][5]

## Libraries

Libraries and DLLs can be produced by the compiler, and a Jai library may be invoked from C code. A program can load dynamic link libraries while it runs.[6][7]

### Compile-time library use

While compiling, the compiler can load a DLL, invoke one of its functions, and use the returned value to initialize a constant. Invoking a library routine during compilation requires a dynamic build of that library.[8][9]

## Custom link commands

A custom link command takes over from the default linking and fully controls the link step. Setting one up takes a metaprogram.[10][11]

When no custom link command is given, default linking is used, and on Windows it finds an installed Visual Studio and its library folders itself. With a custom link command providing the linking, programs compile without needing Visual Studio folders.[12][13]

A custom link step can place binary data into a chosen section, after which the program can look up the symbol at runtime. A metaprogram tells the compiler that its link command is done with `compiler_custom_link_command_is_complete`.[14][15]

[1]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 4:34:41
[2]: @jblow-stream-2021-10-05-compiler-go-brrrrrrrr 3:25:10
[3]: @jblow-stream-2021-11-16-perf 2:28:01
[4]: @valigo-2025-02-27-opengl-loader-library-jai-from-scratch 0:40:10
[5]: @valigo-2025-02-27-opengl-loader-library-jai-from-scratch 0:41:40
[6]: @reddit-2019-07-27-compiler-progress-report-july-2019-ev5dseo
[7]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1 2:23:09
[8]: @tsoding-daily-2026-04-04-raylib-from-jai 2:10:32
[9]: @tsoding-daily-2026-04-04-raylib-from-jai 0:28:40
[10]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 0:38:41
[11]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 0:40:04
[12]: @jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead 0:10:10
[13]: @jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead 0:10:03
[14]: @jblow-stream-modern-c 4:36:25
[15]: @jblow-stream-2019-01-29-short-pre-workday-livestream-custom-link 0:35:51
