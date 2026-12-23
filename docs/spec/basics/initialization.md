# Initialization

Default initialization, initializers, `---` and zero values.

## Default initialization

Variables are initialized by default unless the declaration says otherwise: a variable is set to zero, or to its struct's default values. A struct with no declared defaults has every member set to zero, so its pointer members are null.[1][2][3][4]

## Uninitialized declarations

A declaration whose initializer is `---` is explicitly uninitialized. Its memory is not cleared, so it has no default value, and a zero found there was not put there by the language.[5][6]

## Initializers

`initializer_of(T)` gives the procedure that sets a value of `T` to its defaults. It takes a pointer to the value. The compiler generates it, and it puts zero into the gaps of a struct.[7][8]

## Non-zero initialization data

A struct whose default values are all zero is initialized by clearing its memory.[9][10]

## Global initialization

Outside imperative code, the initial value of a global must be constant. It cannot read a variable or the `context`.[11] A procedure call in a global's initializer runs at compile time. The compiler works out how to initialize a global after type checking.[12][13][14]

[1]: @jblow-stream-2023-06-09-compilerrrrrr 1:51:00
[2]: @andreherman-2026-11-18-pong-from-scratch-jai-1 0:52:47
[3]: @valigo-2026-04-20-why-uninitialized-variables-are-so-extremely 0:22:50
[4]: @tsoding-daily-2023-10-01-compiler-all-you-need-refactoring-without 0:30:38
[5]: @jblow-2014-11-09-default-values-explicit-uninitialization-part-1 1:25:05
[6]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:40:04
[7]: @valigo-2025-01-17-releasing-else-return-macros-today 2:14:26
[8]: @jblow-stream-2026-04-24-deleting-code-very-short-stream-before 0:13:17
[9]: @jblow-stream-2019-01-29-compiler-bug-fixin 2:19:36
[10]: @jblow-stream-2019-10-01-dank-compiler-improvement-memes 0:57:01
[11]: @jblow-stream-2025-07-24-maybe-few-chill-compiler-things-i 0:27:25
[12]: @jblow-2018-02-05-super-stream-sunday-more-compiler-debugging 0:04:34
[13]: @jblow-2018-02-05-super-stream-sunday-more-compiler-debugging 0:09:03
[14]: @jblow-stream-2021-07-21-discussion-about-notes 2:38:06
