# Initialization

Default initialization, initializers, `---` and zero values.

## Default initialization

Variables are zero-initialized by default, and a variable is initialized unless the code explicitly requests otherwise. [@andreherman-2026-11-18-pong-from-scratch-jai-1, 0:52:47] [@jblow-stream-2023-06-09-compilerrrrrr, 1:51:00]

Structs have default initialization: every element of a struct is zero-initialized. [@andreherman-2026-11-18-pong-from-scratch-jai-1, 0:52:47] [@reddit-2019-07-27-compiler-progress-report-july-2019-ev5dseo]

A zero-initialized structure is expected to represent a valid value. [@tsoding-daily-2021-07-04-making-my-text-editor-dramatic, 0:41:03]

Jai does not implicitly zero-fill omitted elements of an initializer. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 1:12:46]

## Initializer code

Initialization logic can be written inline at the point of a declaration. [@jblow-2014-09-19-ideas-about-new-programming-language-games, 0:48:30]

Default values of a stack-allocated value are written out in the generated code. [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:30:17]

Generated initializers write zeros into any gaps in a struct's layout. [@jblow-stream-2026-04-24-deleting-code-very-short-stream-before-goza1fotmqo, 0:13:17]

A struct marked with non-zero init data does not call its initializer when all of its values are zero. [@jblow-stream-2019-01-29-compiler-bug-fixin, 2:19:36]

## Uninitialized declarations

Writing `---` as the initializer of a declaration leaves its memory unset: it is not set to zero, including for a large array of structs, and it does not run the implicit constructor, so its contents are arbitrary. [@jblow-2014-11-09-default-values-explicit-uninitialization-part-2, 0:45:00] [@reddit-2023-12-07-im-porting-piece-code-that-was-kcdcdrs] [@jblow-2014-11-09-default-values-explicit-uninitialization-part-1, 1:25:05]

An uninitialized declaration has no default value. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:40:04]

An uninitialized value cannot safely be destructed. [@jblow-stream-2019-09-04-compiler-progress-report, 1:01:43]

## Global declarations

Outside an imperative scope, a non-constant declaration accepts only constant values as its initializer. [@jblow-2018-02-05-super-stream-sunday-more-compiler-debugging, 0:04:34]

After type checking, the compiler determines how to initialize a global value. [@jblow-2018-02-05-super-stream-sunday-more-compiler-debugging, 0:09:03]

## The `#initializer_of` query

The `#initializer_of` query is not declared in any source module; the compiler creates it on demand. [@valigo-2025-01-17-releasing-else-return-macros-today, 2:14:26]

Applied to a struct, `#initializer_of` returns a procedure that produces a value with the struct's default values. [@valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up, 0:43:04]

When a primitive type is passed to that procedure, no default such as `false` is produced. [@valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up, 0:43:18]
