# Initialization

Default initialization, initializers, `---` and zero values.

## Default initialization

A variable is set to zero when it is declared, unless its declaration explicitly leaves it uninitialized. A struct is default-initialized as well, and each of its elements is set to zero. Zeroing a struct also makes each pointer member null. [@andreherman-2026-11-18-pong-from-scratch-jai-1, 0:52:47] [@jblow-stream-2023-06-09-compilerrrrrr, 1:51:00] [@reddit-2019-07-27-compiler-progress-report-july-2019-ev5dseo] [@tsoding-daily-2023-10-01-compiler-all-you-need-refactoring-without, 0:30:38]

## Explicit uninitialization

A declaration initialized with `---` leaves the memory it declares uninitialized. Explicit uninitialization skips the zeroing that default initialization would otherwise perform. An uninitialized declaration has no default value, so a displayed zero does not show that Jai initialized the value. [@reddit-2023-12-07-im-porting-piece-code-that-was-kcdcdrs] [@jblow-2014-11-09-default-values-explicit-uninitialization-part-1, 1:25:05] [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:40:04]

## Global initialization

Outside an imperative scope, a declaration that is not itself constant may take only a constant value as its initializer. Initialization code of an executable does not run in an arbitrary order when the executable is loaded. [@jblow-2018-02-05-super-stream-sunday-more-compiler-debugging, 0:04:34] [@jblow-stream-2021-07-21-discussion-about-notes, 2:38:06]

## Initializers

`#initializer_of` is a compiler query kind that is created on the fly, not defined in a source module. For a struct, the procedure that `#initializer_of` returns gives default values to the struct's fields. When the procedure is called for a primitive type, no default such as `false` is supplied. Zeros are placed into the holes of a struct by initializer generation. A struct flagged as having non-zero init data skips its initializer when every field is zero. [@valigo-2025-01-17-releasing-else-return-macros-today, 2:14:26] [@valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up, 0:43:04] [@valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up, 0:43:18] [@jblow-stream-2026-04-24-deleting-code-very-short-stream-before-goza1fotmqo, 0:13:17] [@jblow-stream-2019-01-29-compiler-bug-fixin, 2:19:36]
