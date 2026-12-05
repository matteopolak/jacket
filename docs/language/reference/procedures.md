# Procedures

Procedure declarations, types, calls, inlining and notes.

## Terminology

Jai code typically says procedure rather than function, except for a pure function. In the pure sense, a function has no side effects and matches the mathematical notion of one. [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 0:03:56] [@jblow-2015-10-15-demo-self-browsing-code-compiler-message, 0:54:16]

## Procedure values

A procedure is a value, more precisely an r-value. Every procedure is a lambda, and an ordinary function declaration associates a name with a lambda. A procedure may be given as an argument to a function, or stored in a variable. Where a procedure is expected, any expression that yields a procedure of the matching type is accepted. [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 0:17:37] [@jblow-2017-07-28-checking-print-calls, 2:10:01] [@valigo-2026-05-19-world-not-ready-jai, 0:05:52] [@jblow-2017-01-22-demo-renamers-static-if, 0:51:16] [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:52:18]

## Declaration

A procedure declaration writes `::` after the name, which makes the name a constant that cannot be reassigned. The example declares `glInit` with an empty parameter list. [@cakez-2023-11-27-i-tried-jai-can-it-replace, 0:09:12]

```jai
glInit :: () -> ...
```

Each procedure consists of a header and a body, and either part may depend on other declarations, including the other part. A parameter that is not polymorphic must be given a type in a procedure declaration. Declaring a procedure within an enum is not permitted. [@jblow-stream-2019-01-29-happy-fun-compiler-bug-time, 0:23:24] [@jblow-stream-2019-09-04-compiler-cleanup-patrol, 0:38:25] [@jblow-stream-2023-02-20-golden-monkeyfest-22, 3:14:08]

## Parameters

Arguments to a procedure may be known at compile time or supplied at runtime. In a procedure prototype, an argument may omit its identifier and consist of just a type. Every procedure is given a `context` parameter automatically. [@jblow-stream-2021-06-07-editing-text-files-2, 0:51:51] [@jblow-stream-2023-07-21-quality-craftsmanship, 1:42:06] [@context-free-2022-08-01-context-dynamic-scope-lisp-jai-odin, 0:10:13]

## Caller location

The `#caller_location` directive yields where the caller is located in the source. It can serve as the default value of a procedure parameter, and the example gives the parameter `loc` the caller location as its default. [@valigo-2026-05-19-world-not-ready-jai, 0:25:06] [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 2:55:06]

```jai
loc := #caller_location
```

## Body

A procedure may return before the end of its body. A value residing on another procedure's stack may not be used, and doing so is an error. [@jblow-stream-2019-01-29-compiler-programming-reducing-dependencies, 0:32:53] [@jblow-stream-2021-11-14-pre-dinner-compiler-fixing, 0:20:12]

## Calls

A procedure may be referred to before its declaration within an imperative scope. A type given to a function as an argument is treated as a value belonging to that type. A basic operation is meant to resolve its procedure at compile time. The `procedure_of_call` directive reports the target of a call expression without performing the call. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 4:13:41] [@kevin-finn-2021-07-26-investigating-reporting-some-surprising-jai, 0:46:18] [@jblow-stream-2019-01-29-libraries-discussion, 1:24:18] [@jblow-stream-2021-11-30-documentapalooza-day-2, 2:00:10]

## Procedures in structs

A procedure declared in a struct uses that struct only as a namespace; it is not a member of the struct, and the language has no member functions. Code in such a procedure can refer to the struct's member variables, but it cannot treat them as instance members for storing or changing values. A const procedure declared in a struct takes no room in instances of that struct and is absent at run time. [@episode-7-unions-2026-11-24-learning-jai-programming, 0:22:57] [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 1:52:14] [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:12:54] [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:42:43]

## Procedure types

Arrays may hold procedures as their elements. Matching procedure types within a struct literal is not supported. Types are not inferred in every direction; for a procedure, inference comes from substituting arguments. Serializing procedures is not supported by the compiler. [@jblow-stream-2021-12-10-documenting-continued, 1:59:32] [@jblow-stream-2021-03-21-compiler-programming, 3:09:50] [@jblow-2018-05-29-robustness-advanced-polymorphism-cases, 0:43:46] [@jblow-stream-2019-01-29-have-cake-will-program-animation-features, 2:23:47]

## Calling convention

The compiler accepts a procedure declared with `#c_call` whose parameters are `s32`, `WPARAM`, and `LPARAM` and whose return type is `s64`. The example shows such a declaration with three parameters. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 0:26:25]

```jai
low_level_keyboard_proc :: (n_code: s32, wparam: WPARAM, lparam: LPARAM) -> s64 #c_call
```

## Naked procedures

A naked procedure has no compiler-generated code. The programmer therefore writes nearly all of its body as inline assembly. [@valigo-2025-12-08-rewriting-sleep-from-scratch-no-libraries, 0:15:49]

## Dead code elimination

An import inside a procedure is carried out only when the procedure survives dead code elimination. Taking a procedure's address counts as a use of it, so dead code elimination is meant to keep it. [@jblow-2024-09-16-compiler-q-september-2024, 1:29:23] [@tsoding-daily-2022-02-11-automatically-removing-unused-code, 0:42:43]

## Notes and metaprogramming

A metaprogram can read procedure notes at compile time. By default, a metaprogram inspects every procedure, and a flag limits this to procedures that carry notes. Once a procedure has been type checked, its syntax tree may be altered, and the procedure may then be compiled again. [@jblow-stream-2021-07-21-discussion-about-notes, 0:29:54] [@jblow-stream-2026-06-15-game-graphics, 0:09:04] [@absolute-bajoding-2026-11-03-meta-programming-actually-useful, 0:01:06]
