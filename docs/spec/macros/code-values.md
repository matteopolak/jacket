# Code values and #code

A `Code` value holds a piece of program as a syntax tree, which compile-time code can pass around and insert.

## Code values

Applying `#code` to source text produces a value of type `Code`, which holds a syntax tree. The compiler checks that the text inside `#code` parses even when that code never executes. A `Code` value is a compile-time value and has no meaning at run time.[1][2][3][4]

## Code directive

`#code` turns an expression into data where the compiler would otherwise evaluate it, for example to pass it into a macro.[5][6] A braced block after `#code` is code with its own scope, in which local variables may appear.[7][8]

```jai
#code { ... }
```

## Typechecking

### Typed and untyped forms

Without the `typed` form, the expression after `#code` is not typechecked and its identifiers are not looked up where it is written; it only has to make sense where it is inserted. The `#code,typed` form typechecks the expression in the current scope and hands its type information to code that processes the resulting `Code` value.[9][10]

### Type member

Each constant of type `Code` exposes a `type` member, which gives the type of the outermost expression the code represents. Dereferencing `.type` is an error when the `Code` value has no inferred type or is `#code,null`. For a `Code` value that is not constant, `get_root_type` of the `Compiler` module gives a type that is not constant either.[10][9]

## Passing code

### Arguments

A macro or a procedure that runs at compile time can take code as data, and the `#code` prefix passes an expression as an argument, so the callee receives the code.[11][12]

```jai
status1 := h(#code f(3+4+5));
```

### Code parameters and blocks

An implicitly generated `Code` argument takes its enclosing scopes from the place of the macro or procedure call. A braced block that follows `#code` can be passed to a parameter of type `Code`.[13][14][15]

## Compile-time access

`code_of` returns the code that matches its argument, with constants substituted. After parsing and type checking, the compiler makes code visible to the program, which may inspect or alter it during compilation, and code counts as known at compile time once the compiler knows what it is, even when the result of running it is not known.[16][17][18][19]

## Insertion

### Timing

Code supplied by `#code` enters the program at an early compilation stage, ahead of the backend. Inserted code involves no call and therefore adds no call or capture cost.[20][21]

### Representation

Code to be inserted may be a `Code` value, syntax tree nodes from the `Compiler` module, or a string, which is lexed, parsed and type checked during compilation before it is inserted.[22][23][24]

### Source locations

Code built from a string goes into a file that the compiler can display, and errors in it point to the `#insert` that produced it. A generated `Code` node with null location fields receives default locations, and a file pointer on such a node may point only at file messages delivered to the metaprogram. File and line information on inserted code may be changed, so a procedure can span files when each node a metaprogram inserts has its own file and line.[25][26][27][28][29]

### Pasting

Each `#insert` of a `Code` value inserts the expression again, so a macro may evaluate the expression more than once.[30]

### Scope and procedure calls

Inserted code has to resolve in the scope it is inserted into. A procedure call can be assembled programmatically from code nodes for its header and arguments, and the result then goes into a syntax tree.[31][32]

### Limits

The language has no unquote operation for nested code chunks, and code chunks cannot be joined together. A bare operator cannot be given to a macro as code, since code has to be a self-contained subtree of the program.[33][34]

### Errors in generated code

Generated code is parsed and type checked before insertion, and problems in it are reported as ordinary compile errors. Modified or reinserted code is checked again, and it appears in the compiler's message loop. Inserted code remains statically typed, so a string given to an `s64` variable is reported as a mismatch.[35][36][37][38]

[1]: @valigo-2026-05-19-world-not-ready-jai 0:08:24
[2]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:51:58
[3]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:33:04
[4]: @reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1 289
[5]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:11:30
[6]: @jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs 2:02:26
[7]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:28:10
[8]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso 3:13:52
[9]: @jblow-stream-2022-03-12-ui-situation 2:30:02
[10]: @jblow-stream-2022-03-10-twitch-partner-swag-unboxing 1:27:31
[11]: @valigo-2026-05-19-world-not-ready-jai 0:10:36
[12]: @jblow-stream-2022-03-10-twitch-partner-swag-unboxing 0:39:33
[13]: @reddit-2022-11-15-question-about-insert-string-iwfr1xo
[14]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 1:17:14
[15]: @nuno-afonso-2020-01-29-joy-programming-jai-part-9-macros 0:30:03
[16]: @reddit-2021-03-29-soa-memory-layout-still-focus-jai-gsqmqbi
[17]: @bit-enthusiastic-2026-09-22-making-meta-programming-c-possible-from 0:02:48
[18]: @jblow-stream-2021-10-24-late-night-compiler-bugsnax 0:14:07
[19]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 0:58:06
[20]: @jblow-stream-2022-03-13-ui-situation 3:51:33
[21]: @jblow-stream-2022-03-13-ui-situation 3:50:32
[22]: @orphen-2026-01-15-game-zero-metaprogramming-part-ecs 0:00:43
[23]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:25:10
[24]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:24:57
[25]: @valigo-2026-05-19-world-not-ready-jai 0:29:07
[26]: @jblow-stream-delivering-value-people 1:05:26
[27]: @jblow-stream-delivering-value-people 1:05:38
[28]: @jblow-stream-2021-03-21-compiler-attacc-bacc-end-2 1:00:12
[29]: @jblow-stream-2021-03-21-compiler-attacc-bacc-end-2 0:59:26
[30]: @x-2020-03-04-1235092405017137152
[31]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 0:36:09
[32]: @valigo-2025-10-15-test-runner-from-scratch-advanced 3:28:52
[33]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:35:30
[34]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 3:12:47
[35]: @valigo-2026-05-19-world-not-ready-jai 0:30:59
[36]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:20:44
[37]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 0:48:22
[38]: @valigo-2026-05-19-world-not-ready-jai 0:10:55
