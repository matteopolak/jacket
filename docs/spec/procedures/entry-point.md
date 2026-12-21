# The program entry point

`main` and how the compiler picks the entry point.

## Designating the entry point

A program's entry point is the function named `main`, and the compiler searches for functions with that name and tags them as the entry point. The entry point must be declared in global scope, and a function definition for it is written as `main :: ()`.[1][2][3][4]

## Signature

The entry point takes no arguments and returns no values, and the compiler rejects an entry point that declares arguments. It must not be foreign, polymorphic, or compile-time-only.[5][6][7]

## Restrictions

A procedure named `main` cannot be an intrinsic, and the entry point cannot be marked `compiler`.[8][9]

## Generated entry point

The compiler generates an entry point that calls `main` and halts after `main` returns. An empty entry point name string selects the default entry point.[10][11]

## Missing entry point

Compilation fails when the source has no entry point, even if its compile-time code runs. When the compiler cannot find the entry point procedure, it reports a general error, because there is no source location to attach the error to.[12][13]

[1]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:25:51
[2]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 0:07:37
[3]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 0:24:31
[4]: @tsoding-daily-2022-06-21-trying-jai-language-first-time 0:27:33
[5]: @valigo-2026-05-19-world-not-ready-jai 0:04:17
[6]: @jblow-2017-07-27-compiler-debugging-message-phase-loop 1:07:40
[7]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 0:32:18
[8]: @jblow-2019-04-05-compiler-programming-intrinsics-memcpy-memset 0:36:22
[9]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 1:29:43
[10]: @tsoding-daily-2021-06-03-what-functions-actually-compile 0:09:32
[11]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 2:45:16
[12]: @tsoding-daily-2026-04-04-raylib-from-jai 0:13:16
[13]: @tsoding-daily-2021-06-03-what-functions-actually-compile 1:46:31
