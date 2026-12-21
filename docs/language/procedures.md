# Procedures

Procedure declarations, types, calls, inlining and notes.

## Terminology

Jai uses the word procedure for what most other languages call a function. A procedure is a value, specifically an r-value, and every procedure is a lambda. A procedure declaration binds a name to a lambda. A function is a procedure with no side effects. Code generally says procedure and reserves function for pure procedures. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:26:22] [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 0:17:37] [@jblow-2017-07-28-checking-print-calls, 2:10:01] [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 0:03:56] [@jblow-2015-10-15-demo-self-browsing-code-compiler-message, 0:54:16]

## Declaration

A procedure is declared by writing `::` after its name, and the name then denotes a constant that cannot be changed. The header and body of a procedure may each depend on other things and on one another. Arguments in a prototype may omit the identifier and consist only of a type. Parameters that are not polymorphic need a type in a procedure declaration. Forward references to procedures are allowed within an imperative scope, and a procedure cannot be declared inside an enum. [@cakez-2023-11-27-i-tried-jai-can-it-replace, 0:09:12] [@jblow-stream-2019-01-29-happy-fun-compiler-bug-time, 0:23:24] [@jblow-stream-2023-07-21-quality-craftsmanship, 1:42:06] [@jblow-stream-2019-09-04-compiler-cleanup-patrol, 0:38:25] [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 4:13:41] [@jblow-stream-2023-02-20-golden-monkeyfest-22, 3:14:08]

## Procedures in structs

A procedure written inside a struct uses the struct as its namespace. It is a static member, not a member function, and a struct has no member functions. A procedure declared inside a struct can refer to the struct's member variables, but it cannot use them to store values or to act on them as instance members. [@episode-7-unions-2026-11-24-learning-jai-programming, 0:22:57] [@jblow-stream-2019-09-04-learning-adts-clojure-transpiled-wasm-aws, 1:46:47] [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:12:54]

## Parameters

Each procedure accepts compile-time or runtime arguments. By default, each procedure is given a context parameter. [@jblow-stream-2021-06-07-editing-text-files-2, 0:51:51] [@context-free-2022-08-01-context-dynamic-scope-lisp-jai-odin, 0:10:13]

A parameter can take `#caller_location` as its default value, so that an omitted argument supplies the location of the caller. The value is the place in the source where the caller's code lies. The example below shows a parameter whose default is `#caller_location`. [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 2:55:06] [@valigo-2026-05-19-world-not-ready-jai, 0:25:06]

```jai
loc := #caller_location
```

## Procedure values

A procedure may be passed as an argument to another procedure or assigned to a variable. An array can contain procedures. Any expression that yields a procedure of matching type is accepted where a procedure is required. An argument that is a type is handled like a value of that type. [@valigo-2026-05-19-world-not-ready-jai, 0:05:52] [@jblow-stream-2021-12-10-documenting-continued, 1:59:32] [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:52:18] [@jblow-2017-01-22-demo-renamers-static-if, 0:51:16] [@kevin-finn-2021-07-26-investigating-reporting-some-surprising-jai, 0:46:18]

## Call resolution

The `procedure_of_call` directive identifies the procedure that a call expression would invoke, without calling it. The intended model is that the called procedure is determined at compile time. [@jblow-stream-2021-11-30-documentapalooza-day-2, 2:00:10] [@jblow-stream-2019-01-29-libraries-discussion, 1:24:18]

## Type inference

Procedure types are inferred by procedure substitution. Types are not inferred arbitrarily in every direction. [@jblow-2018-05-29-robustness-advanced-polymorphism-cases, 0:43:46]

## Calling convention

A procedure declared with `#c_call` is accepted by the compiler. The example below shows such a declaration, with `s32`, `WPARAM` and `LPARAM` parameters and an `s64` result. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 0:26:25]

```jai
low_level_keyboard_proc :: (n_code: s32, wparam: WPARAM, lparam: LPARAM) -> s64 #c_call
```

## Naked procedures

The compiler generates no code for a naked procedure. The programmer supplies nearly all of the body as inline assembly. [@valigo-2025-12-08-rewriting-sleep-from-scratch-no-libraries, 0:15:49]

## Runtime presence

Neither procedures nor structs are present at runtime, so they cannot be invoked in that form. A const procedure takes no room in instances of the struct that declares it. Obtaining a procedure's address counts as a use of that procedure. Referring to a value that sits on the stack of another procedure is an error. [@jblow-stream-2020-06-22-programming-compiler-stuff, 2:05:00] [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:42:43] [@tsoding-daily-2022-02-11-automatically-removing-unused-code, 0:42:43] [@jblow-stream-2021-11-14-pre-dinner-compiler-fixing, 0:20:12]

## Notes and type information

Compile-time code can read the notes attached to procedures. With `#type_info_procedures_are_void`, each procedure in `Type_Info` is stored as a void pointer when its concrete procedure type is unnecessary. Procedure names and locations remain available, which reduces the amount of `Type_Info` data. [@jblow-stream-2021-07-21-discussion-about-notes, 0:29:54] [@jblow-stream-chaos-can-we-kill-him, 1:42:23]
