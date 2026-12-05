# Code values and #code

`#code` values, code parameters, `code_of` and inserting code into a macro.

## Code values

Using `#code` produces a value whose type is `code`. [@valigo-2026-05-19-world-not-ready-jai, 0:08:24]

The type `code` stands for an arbitrary syntax tree of the language. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:51:58]

A `code` value does nothing at runtime. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 289]

A `code` value may be given to a procedure as data. [@valigo-2026-05-19-world-not-ready-jai, 0:10:36]

Code can be manipulated directly at compile time. [@reddit-2021-03-29-soa-memory-layout-still-focus-jai-gsqmqbi]

## The `#code` directive

The braces after `#code` mark their contents as code. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:28:10]

```jai
#code { ... }
```

The contents of `#code` must be syntactically valid, and the compiler checks that they parse even when the code is never executed. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:32:51] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:33:04]

Code given by `#code` enters the program early in compilation, ahead of the backend. [@jblow-stream-2022-03-13-ui-situation-aw6p0qyyze0, 3:51:33]

Inserting with `#code` does not count as a call, and it adds no call or capture cost. [@jblow-stream-2022-03-13-ui-situation-aw6p0qyyze0, 3:50:32]

## Name resolution with `typed`

Unless `typed` is given, the expression after `#code` is left unchecked, and its names are not resolved where the code is written. [@jblow-stream-2022-03-12-ui-situation, 2:30:02]

With `#code,typed`, the expression is type-checked in the current scope, and the resulting type information is handed to whatever processes the `Code` value. [@jblow-stream-2022-03-12-ui-situation, 2:30:02] [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 1:27:31]

## The `code` directive

The `code` directive marks an expression to be passed as data in cases where the compiler would not otherwise read it as a code node. [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 2:11:30]

The `code` directive captures the code of an expression. [@jblow-stream-2023-02-18-compiler-q-people, 0:44:30]

```jai
code f of x plus y times z
```

A `code` directive holds a scope. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso, 3:13:52]

`code typed` is a form of the code directive. [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 1:08:39]

The expression of `code typed` is resolved and type-checked within a local scope, so routines can see its type information. [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 1:08:20]

## Code templates

Within a code template, `#1` can serve as a wildcard. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 206]

```jai
#code f(#1 + y * z);
```

## The `type` member of `Code`

For a constant `Code` value, the `type` member can be dereferenced to get the type of the expression at the root of the code. [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 1:27:31]

## Passing code as arguments

A `#code` expression can serve as a call argument, and with `#code,typed` the call's status is `.SUCCESS`. [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 0:39:33]

```jai
status2 := h(#code,typed f(3+4+5));
assert(status2 == .SUCCESS);
```

## Code parameters of macros

A macro can take a parameter whose type is written as the identifier `code`. [@nuno-afonso-2020-01-29-joy-programming-jai-part-9-macros, 0:30:03]

```jai
my_code is code
```

A code block written after `#code` can supply a `Code` argument to a macro. [@reddit-2022-11-15-question-about-insert-string-iwfr1xo]

```jai
#code { x += 7 }
```

Handing an expression to a macro as `code` lets the macro examine and place it without a prior type check. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 1:07:50]

The `code` directive is the means of giving a code value to a macro. [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 2:02:26]

Isolated operators cannot be given to a macro as code, because code must be a coherent subtree of the program. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 3:12:47]

An implicitly generated `Code` argument takes its enclosing scopes from the site where the macro or procedure is invoked. [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 1:17:14]

## Macros

A macro that pastes the expression after `#code` may paste it more than once, and each paste evaluates it again. [@x-2020-03-04-1235092405017137152]

A macro written with `#code` is not a lambda. [@x-2020-03-04-1235094153098170369]

With `no_block` written on `#code`, the macro body is not treated as a block. [@jblow-stream-2020-12-03-programming-compiler-bugs-then-maybe-game, 4:12:31]

Passing a macro's received code to `insert_internal` places it into the macro's internal code. [@nuno-afonso-2020-01-29-joy-programming-jai-part-9-macros, 0:30:40]

## `code_of`

`code_of` returns the code for its argument once constants have been substituted into that argument. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:58:06]

## Inserting code

### Strings and syntax trees

The compiler accepts code for insertion either as a string or as nodes of the syntax tree from the `Compiler` modules. [@orphen-2026-01-15-game-zero-metaprogramming-part-ecs, 0:00:43] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:25:10]

A string inserted as code is lexed, parsed and type-checked during compilation before the compiler places it in the program. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:24:57]

Code produced from a string is saved in a file the compiler can display, and that file points to the origin of the inserted text. [@valigo-2026-05-19-world-not-ready-jai, 0:29:07]

A procedure-call node can be inserted unchanged when it needs neither new declarations nor backticks. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 2:48:00]

A program can construct a procedure call from a header and argument nodes, and then place it into a syntax tree. [@valigo-2025-10-15-test-runner-from-scratch-advanced, 3:28:52]

Nested code chunks cannot be unquoted, and code chunks cannot be joined together. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:35:30]

### Locations

Inserted code may have its file and line numbers altered for debugging. [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-2, 1:00:12]

A generated `Code` node whose location fields are null receives default locations when it is imported. [@jblow-stream-2021-06-29-delivering-value-people, 1:05:26]

### Checks on inserted code

Generated code, including code that is changed or reinserted, passes through parsing and static type checking before it enters the program. [@valigo-2026-05-19-world-not-ready-jai, 0:30:59] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:48:22]

Changed or reinserted code is visible in the message loop of the compiler. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:48:22]

Inserted code is still checked statically, so a string assigned to an `s64` target is a type mismatch. [@valigo-2026-05-19-world-not-ready-jai, 0:10:55]

Code inserted into a scope has to resolve its names in the scope that receives it. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 0:36:09]

## Errors

Reading `.type` from a `Code` value without an inferred type is an error, and so is reading it from `#code,null`. [@jblow-stream-2022-03-12-ui-situation, 2:30:02]

Problems in generated code are reported as ordinary compile errors. [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 2:20:44]
