# Code values and #code

`#code` values, code parameters, `code_of` and inserting code into a macro.

## Code values

Applying `#code` to source text produces a value of type `code`. A `code` value is a data type standing for a syntax tree of arbitrary shape, and the compiler checks that the text inside `#code` parses even when that code never executes. Such a value is meaningless at runtime.[1][2][3][4]

## Code directive

The enclosed text forms a scope, and a code block has its own scope in which local variables may appear. An anonymous code block opens a new local scope. Source enclosed in braces after `#code` is treated as code.[5][6][7][8]

```jai
#code { ... }
```

The `#code` directive treats an expression as data in cases where the default parse would not give a code node. It can also send a code value into a macro.[9][10]

## Typechecking

### Typed and untyped forms

Without the `typed` form, the expression after `#code` is not typechecked, and identifiers inside it are left unresolved at their place of definition. The `#code,typed` form takes an expression, not a statement or a block; it typechecks the expression in the current scope and hands its type information to code that processes the resulting `Code` value.[11][12]

### Type member

Each constant of type `Code` exposes a `type` member, which gives the type of the outermost expression the code represents. A `#code { ... }` block has the type `void`, which lets a macro that returns `body.type` take blocks and expressions alike.[13] A macro's result type may also use the member inside a larger type, such as `*body.type`, `[] body.type` or `Box(body.type)`. Dereferencing `.type` is an error when the `Code` value has no inferred type or is `#code,null`.[12][11]

`#code,null` is the empty code, and a `Code` variable that was never set holds it too. As a condition it is false, both at run time and in `#if`; `#code null`, which holds the expression `null`, is true.

## Passing code

### Arguments

Functions can take code as data. The `#code` prefix can pass an expression as an argument, so the callee receives it as code.[14][15]

```jai
status1 := h(#code f(3+4+5));
```

### Code parameters and blocks

An implicitly generated `Code` argument takes its enclosing scopes from the macro or procedure invocation site. A braced code block that follows `#code` can be passed to a macro as a `Code` parameter. A macro may declare a parameter of type `code`.[16][17][18]

```jai
my_code is code
```

### Wildcards

A design shown for `#code` templates makes `#1` a wildcard.[19] jaic has no wildcards and rejects `#1`.

```jai
#code f(#1 + y * z);
```

## Compile-time access

After parsing and typechecking, the compiler makes code visible to the user, who may inspect or alter it during compilation. Code counts as known at compile time once the compiler knows what it is, even when the result of running it is not known. `code_of` returns the code that matches its argument, with constants substituted.[20][21][22][23]

## Insertion

### Timing

Code supplied by `#code` enters the program at an early compilation stage, ahead of the backend. Inserted code involves no call and therefore adds no call or capture cost.[24][25]

### Representation

Code may be supplied for insertion as a string, as syntax tree nodes that the Compiler modules provide, or as a syntax tree directly. A string inserted this way is parsed, lexed, and typechecked during compilation, before it is inserted.[26][27][28]

### Source locations

Code built from a string goes into a file the compiler displays, and a pointer marks where the inserted text came from. A dynamically generated `Code` node with null location fields receives default locations. A file pointer on such a node may point only at file messages delivered to the metaprogram. File and line information attached to inserted code may be changed, and a procedure can span files when each node a metaprogram inserts has file and line information assigned.[29][30][31][32][33]

### Pasting

Each paste the macro performs reinserts the expression written after `#code`, so the macro may evaluate that expression more than once. A macro defined through `#code` is distinct from a lambda. Adding the `no_block` option to `#code` stops the macro body from counting as a block.[34][35][36]

### Scope and procedure calls

Inserted code has to resolve in the scope it is inserted into. A call to a procedure, given as a code node, may go into a scope unchanged when it needs neither fresh declarations nor backticks. A procedure call can also be assembled programmatically from code nodes for its header and arguments, and the result then goes into a syntax tree.[37][38][39]

### Limits

The language has no unquote operation for nested code chunks, and code chunks cannot be joined together. A bare operator cannot be given to a macro as code, since code has to be a self-contained subtree of the program.[40][41]

### Errors in generated code

Code produced by generation is parsed and typechecked ahead of insertion, and problems in it surface as standard compile errors. Modified or reinserted code is parsed and typechecked again, and it appears in the compiler's message loop. Inserted code remains statically typed, so a string given to an `s64` value is reported as a mismatch.[42][43][44][45]

[1]: @valigo-2026-05-19-world-not-ready-jai 0:08:24
[2]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:51:58
[3]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:33:04
[4]: @reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1 289
[5]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:28:10
[6]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso 3:13:52
[7]: @steven-mccauley-2026-11-25-learning-jai-programming-episode-8 0:01:47
[8]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 1:24:26
[9]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:11:30
[10]: @jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs 2:02:26
[11]: @jblow-stream-2022-03-12-ui-situation 2:30:02
[12]: @jblow-stream-2022-03-10-twitch-partner-swag-unboxing 1:27:31
[13]: @gabrielmfern/forbear forbear.jai:6913
[14]: @valigo-2026-05-19-world-not-ready-jai 0:10:36
[15]: @jblow-stream-2022-03-10-twitch-partner-swag-unboxing 0:39:33
[16]: @reddit-2022-11-15-question-about-insert-string-iwfr1xo
[17]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 1:17:14
[18]: @nuno-afonso-2020-01-29-joy-programming-jai-part-9-macros 0:30:03
[19]: @reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1 206
[20]: @reddit-2021-03-29-soa-memory-layout-still-focus-jai-gsqmqbi
[21]: @bit-enthusiastic-2026-09-22-making-meta-programming-c-possible-from 0:02:48
[22]: @jblow-stream-2021-10-24-late-night-compiler-bugsnax 0:14:07
[23]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 0:58:06
[24]: @jblow-stream-2022-03-13-ui-situation 3:51:33
[25]: @jblow-stream-2022-03-13-ui-situation 3:50:32
[26]: @orphen-2026-01-15-game-zero-metaprogramming-part-ecs 0:00:43
[27]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:25:10
[28]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:24:57
[29]: @valigo-2026-05-19-world-not-ready-jai 0:29:07
[30]: @jblow-stream-delivering-value-people 1:05:26
[31]: @jblow-stream-delivering-value-people 1:05:38
[32]: @jblow-stream-2021-03-21-compiler-attacc-bacc-end-2 1:00:12
[33]: @jblow-stream-2021-03-21-compiler-attacc-bacc-end-2 0:59:26
[34]: @x-2020-03-04-1235092405017137152
[35]: @x-2020-03-04-1235094153098170369
[36]: @jblow-stream-2020-12-03-programming-compiler-bugs-then-maybe-game 4:12:31
[37]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 0:36:09
[38]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 2:48:00
[39]: @valigo-2025-10-15-test-runner-from-scratch-advanced 3:28:52
[40]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:35:30
[41]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 3:12:47
[42]: @valigo-2026-05-19-world-not-ready-jai 0:30:59
[43]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:20:44
[44]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 0:48:22
[45]: @valigo-2026-05-19-world-not-ready-jai 0:10:55
