# Procedures

Procedure declarations, types, calls, inlining and notes.

## Terminology

The term procedure is used in Jai for what many other languages call a function. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:26:22]

Every procedure is a lambda. [@jblow-2017-07-28-checking-print-calls, 2:10:01]

A plain procedure declaration associates a name with the lambda it defines. [@jblow-2017-07-28-checking-print-calls, 2:10:01]

A procedure counts as a value, and it is an r-value. [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 0:17:37]

## Declaration

A procedure consists of a header and a body, and either part may depend on other declarations, including other procedures. [@jblow-stream-2019-01-29-happy-fun-compiler-bug-time, 0:23:24]

Arguments in a prototype may consist of a type alone, with no identifier. [@jblow-stream-2023-07-21-quality-craftsmanship, 1:42:06]

Parameters that are not polymorphic must be given types in a procedure declaration. [@jblow-stream-2019-09-04-compiler-cleanup-patrol, 0:38:25]

Within an imperative scope, a procedure can be referenced before its declaration appears. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 4:13:41]

### Structs and enums

A procedure declared inside a struct uses that struct as a namespace, and since the language has no member functions, it does not belong to an instance as a member. [@episode-7-unions-2026-11-24-learning-jai-programming, 0:22:57] [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 1:52:14]

Inside such a procedure, code can refer to the struct's member variables, but it cannot store values in them or treat them as per-instance data. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:12:54]

A const procedure declared inside a struct takes no space in instances of that struct and exists in no runtime form. [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:42:43]

An enum body does not accept procedure declarations. [@jblow-stream-2023-02-20-golden-monkeyfest-22, 3:14:08]

## Arguments and context

A context parameter is supplied to each procedure automatically. [@context-free-2022-08-01-context-dynamic-scope-lisp-jai-odin, 0:10:13]

A procedure accepts arguments that are known at compile time or only at runtime. [@jblow-stream-2021-06-07-editing-text-files-2, 0:51:51]

Supplying a type as an argument makes the argument count as a value of the type given. [@kevin-finn-2021-07-26-investigating-reporting-some-surprising-jai, 0:46:18]

A parameter can default to `#caller_location`, which is the location in the source where the call is made, as the declaration below shows. [@jblow-stream-2021-03-29-compiler-thread-stuff, 4:27:15] [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 2:55:06] [@valigo-2026-05-19-world-not-ready-jai, 0:25:06]

```jai
lock :: (using m: *Mutex, loc := #caller location)
```

## Procedure values

A procedure can be passed to other procedures and assigned to variables. [@valigo-2026-05-19-world-not-ready-jai, 0:05:52]

Where a procedure is required, an expression yielding a procedure of compatible type is accepted. [@jblow-2017-01-22-demo-renamers-static-if, 0:51:16]

Saved data can name a procedure with a string in place of the procedure's pointer. [@jblow-stream-2019-01-29-game-engine-programming-making-undo-data, 0:12:24]

An array may hold procedures as its elements. [@jblow-stream-2021-12-10-documenting-continued, 1:59:32]

## Calls

The `procedure_of_call` directive reports the procedure a call expression would invoke, and it does not perform the call. [@jblow-stream-2021-11-30-documentapalooza-day-2, 2:00:10]

## Type information and inference

The directive `#type_info_procedures_are_void` shrinks the Type_Info data kept for procedures when their exact types are not required, and it still records each procedure's name and location. [@jblow-stream-2021-08-17-chaos-can-we-kill-him, 1:42:23]

Procedure types are inferred from substitution, and inference does not run in every direction. [@jblow-2018-05-29-robustness-advanced-polymorphism-cases, 0:43:46]

## Calling convention

A procedure declared with `#c_call` may return `s64` and accept arguments of types `s32`, `WPARAM`, and `LPARAM`, as the declaration below shows. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 0:26:25]

```jai
low_level_keyboard_proc :: (n_code: s32, wparam: WPARAM, lparam: LPARAM) -> s64 #c_call
```

## Dead code elimination

Obtaining a procedure's address counts as a use of it, and dead code elimination is expected to retain the procedure. [@tsoding-daily-2022-02-11-automatically-removing-unused-code, 0:42:43]

An import written inside a procedure takes effect only when dead code elimination leaves that procedure in place. [@jblow-2024-09-16-compiler-q-september-2024, 1:29:23]

## Notes

During compilation, a metaprogram can examine procedure notes and register matching procedures with the console command system or as key-map handlers. [@jblow-stream-2021-07-21-discussion-about-notes, 0:29:54]

A metaprogram inspects every procedure by default, and a flag can limit inspection to procedures carrying notes. [@jblow-stream-2026-06-15-game-graphics, 0:09:04]

### Key-map handlers

A key-map handler may be a procedure without arguments, which handles presses, or a procedure with one bool parameter, which controls key-toggle behavior. [@jblow-stream-2021-07-21-discussion-about-notes, 0:36:04]

## Errors

Using a value that lives on another procedure's stack is an error. [@jblow-stream-2021-11-14-pre-dinner-compiler-fixing, 0:20:12]

Registering a procedure with any other signature through the key-map registration overloads is a compile-time error. [@jblow-stream-2021-07-21-discussion-about-notes, 0:36:10]
