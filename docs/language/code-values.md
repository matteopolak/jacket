# Code values and #code

`#code` values, code parameters, `code_of` and inserting code into a macro.

## Code values

Applying `#code` to source text produces a value of type `code`. A `code` value is a data type standing for a syntax tree of arbitrary shape, and the compiler checks that the text inside `#code` parses even when that code never executes. Such a value is meaningless at runtime. [@valigo-2026-05-19-world-not-ready-jai, 0:08:24] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:51:58] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:33:04] [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 289]

## Code directive

The enclosed text forms a scope, and a code block has its own scope in which local variables may appear. An anonymous code block opens a new local scope. Source enclosed in braces after `#code` is treated as code. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:28:10] [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso, 3:13:52] [@steven-mccauley-2026-11-25-learning-jai-programming-episode-8, 0:01:47] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:24:26]

```jai
#code { ... }
```

The `#code` directive treats an expression as data in cases where the default parse would not give a code node. It can also send a code value into a macro. [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 2:11:30] [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 2:02:26]

## Typechecking

### Typed and untyped forms

Without the `typed` form, the expression after `#code` is not typechecked, and identifiers inside it are left unresolved at their place of definition. The `#code,typed` form typechecks the expression in the current scope and hands its type information to code that processes the resulting `Code` value. [@jblow-stream-2022-03-12-ui-situation, 2:30:02] [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 1:27:31]

### Type member

Each constant of type `Code` exposes a `type` member, which gives the type of the outermost expression the code represents. A `#code { ... }` block has the type `void`, which lets a macro that returns `body.type` take blocks and expressions alike. [@gabrielmfern/forbear, forbear.jai:6913] Dereferencing `.type` is an error when the `Code` value has no inferred type or is `#code,null`. [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 1:27:31] [@jblow-stream-2022-03-12-ui-situation, 2:30:02]

## Passing code

### Arguments

Functions can take code as data. The `#code` prefix can pass an expression as an argument, so the callee receives it as code. [@valigo-2026-05-19-world-not-ready-jai, 0:10:36] [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 0:39:33]

```jai
status1 := h(#code f(3+4+5));
```

### Code parameters and blocks

An implicitly generated `Code` argument takes its enclosing scopes from the macro or procedure invocation site. A braced code block that follows `#code` can be passed to a macro as a `Code` parameter. A macro may declare a parameter of type `code`. [@reddit-2022-11-15-question-about-insert-string-iwfr1xo] [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 1:17:14] [@nuno-afonso-2020-01-29-joy-programming-jai-part-9-macros, 0:30:03]

```jai
my_code is code
```

### Wildcards

Inside a `#code` template, `#1` acts as a wildcard. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 206]

```jai
#code f(#1 + y * z);
```

## Compile-time access

After parsing and typechecking, the compiler makes code visible to the user, who may inspect or alter it during compilation. Code counts as known at compile time once the compiler knows what it is, even when the result of running it is not known. `code_of` returns the code that matches its argument, with constants substituted. [@reddit-2021-03-29-soa-memory-layout-still-focus-jai-gsqmqbi] [@bit-enthusiastic-2026-09-22-making-meta-programming-c-possible-from, 0:02:48] [@jblow-stream-2021-10-24-late-night-compiler-bugsnax, 0:14:07] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:58:06]

## Insertion

### Timing

Code supplied by `#code` enters the program at an early compilation stage, ahead of the backend. Inserted code involves no call and therefore adds no call or capture cost. [@jblow-stream-2022-03-13-ui-situation, 3:51:33] [@jblow-stream-2022-03-13-ui-situation, 3:50:32]

### Representation

Code may be supplied for insertion as a string, as syntax tree nodes that the Compiler modules provide, or as a syntax tree directly. A string inserted this way is parsed, lexed, and typechecked during compilation, before it is inserted. [@orphen-2026-01-15-game-zero-metaprogramming-part-ecs, 0:00:43] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:25:10] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:24:57]

### Source locations

Code built from a string goes into a file the compiler displays, and a pointer marks where the inserted text came from. A dynamically generated `Code` node with null location fields receives default locations. A file pointer on such a node may point only at file messages delivered to the metaprogram. File and line information attached to inserted code may be changed, and a procedure can span files when each node a metaprogram inserts has file and line information assigned. [@valigo-2026-05-19-world-not-ready-jai, 0:29:07] [@jblow-stream-delivering-value-people, 1:05:26] [@jblow-stream-delivering-value-people, 1:05:38] [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-2, 1:00:12] [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-2, 0:59:26]

### Pasting

Each paste the macro performs reinserts the expression written after `#code`, so the macro may evaluate that expression more than once. A macro defined through `#code` is distinct from a lambda. Adding the `no_block` option to `#code` stops the macro body from counting as a block. [@x-2020-03-04-1235092405017137152] [@x-2020-03-04-1235094153098170369] [@jblow-stream-2020-12-03-programming-compiler-bugs-then-maybe-game, 4:12:31]

### Scope and procedure calls

Inserted code has to resolve in the scope it is inserted into. A call to a procedure, given as a code node, may go into a scope unchanged when it needs neither fresh declarations nor backticks. A procedure call can also be assembled programmatically from code nodes for its header and arguments, and the result then goes into a syntax tree. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 0:36:09] [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 2:48:00] [@valigo-2025-10-15-test-runner-from-scratch-advanced, 3:28:52]

### Limits

The language has no unquote operation for nested code chunks, and code chunks cannot be joined together. A bare operator cannot be given to a macro as code, since code has to be a self-contained subtree of the program. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:35:30] [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 3:12:47]

### Errors in generated code

Code produced by generation is parsed and typechecked ahead of insertion, and problems in it surface as standard compile errors. Modified or reinserted code is parsed and typechecked again, and it appears in the compiler's message loop. Inserted code remains statically typed, so a string given to an `s64` value is reported as a mismatch. [@valigo-2026-05-19-world-not-ready-jai, 0:30:59] [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 2:20:44] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:48:22] [@valigo-2026-05-19-world-not-ready-jai, 0:10:55]
