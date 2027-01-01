# The Compiler module interface

Procedures and types of the `Compiler` module available to a metaprogram.

## Code retrieval

`compiler_get_code()` may be given an optional second argument, which supplies the scope that is copied into the returned `Code`.[1]

## Reporting

`compiler_report(message, loc, mode)` reports a problem at `loc`, which is the call site by default.[2] `mode` selects an error, a warning or information, and is an error by default.[3] `.ERROR_CONTINUABLE` reports an error and lets the reporting code go on, so that it can report more than one.[4] After a `.WARNING` the build continues.[5] A second form takes a file name, line number and character number in place of a location.[6]

## Compiler availability

The compiler can be used as a library while code runs at compile time, but it is not available to code that runs at runtime. A call to `compiler_report` made at runtime stops the program with an error, because the compiler's routines may be called only from inside the compiler.[7][8]

[1]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 1:17:14
[2]: @valigo-2026-05-19-world-not-ready-jai 0:22:24
[3]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 0:02:03
[4]: @ostef/Fenetres module.jai:372
[5]: @cbouwense/terraria-clone build.jai:123
[6]: @brokenprogrammer/quake-mdl-viewer build.jai:135
[7]: @valigo-2025-02-27-opengl-loader-library-jai-from-scratch 2:30:48
[8]: @jblow-stream-2021-03-22-metaprogram-stuff 1:28:45
