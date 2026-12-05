# The program entry point

`main` and how the compiler picks the entry point.

## Declaration

The compiler searches for procedures named `main` and flags each one as the entry point of the program. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:25:51] [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 0:07:37] The entry point must appear at global scope. [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 0:24:31] A procedure named `main` is declared as `main :: ()`. [@tsoding-daily-2022-06-21-trying-jai-language-first-time, 0:27:33]

## Signature

The `main` entry point takes no arguments and returns no values; the compiler rejects an entry point declared with arguments and requires it to return void. [@valigo-2026-05-19-world-not-ready-jai, 0:04:17] [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 0:32:18] [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 0:32:53]

## Restrictions

The `main` procedure must not be foreign, polymorphic, or compile-time-only. [@jblow-2017-07-27-compiler-debugging-message-phase-loop, 1:07:40]
Marking the procedure `main` as an intrinsic is not permitted. [@jblow-2019-04-05-compiler-programming-intrinsics-memcpy-memset, 0:36:22]
Marking the entry point with `compiler` is not allowed. [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 1:29:43]

## Selection

Specifying an empty string as the entry point name selects the default entry point. [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 2:45:16]

## Startup

The compiler generates an entry point that calls `main` and stops once `main` returns. [@tsoding-daily-2021-06-03-what-functions-actually-compile, 0:09:32] Runtime support supplies the system entry point startup procedure. [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 1:32:47]

## Errors

A source file without an entry point fails to compile, even when its code runs at compile time. [@tsoding-daily-2026-04-04-raylib-from-jai, 0:13:16] When the compiler cannot locate the entry point procedure, it reports an error that has no source location. [@tsoding-daily-2021-06-03-what-functions-actually-compile, 1:46:31]
