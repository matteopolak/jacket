# Macro expansion and scope

How a macro call is expanded, where its names resolve and what it can see or export.

## Macro calls and expansion

### Form and expansion

A macro call has the form of a procedure call, but expansion copies the macro's code and places it at the call site rather than performing a call.[1][2][3]

### Repetition and pipeline stage

Each use of a macro is expanded separately, whereas polymorphic procedure instances with the same type arguments are merged into one. A macro expansion may itself contain macros. The compiler handles macros no earlier than the type checker stage of its pipeline. A metaprogram gives access to the expanded code of a macro for inspection.[4][5][6][7]

## Arguments and declarations

### Arguments

A `for` expansion receives the loop body as a `Code` argument and places it with `#insert`. A macro can take varargs. `#expand` turns a procedure body into a macro with its own scope, and the body refers to names outside that scope through backticks or a `Scope`.[8][9][10]

### Declarations

A declaration made by a macro enters the surrounding scope once the compiler has inferred it. The macro below declares a local of type `Thing` and prints it.[11][12]

```jai
InsertMember :: () #expand {
    thing: Thing;
    print("%\n", thing);
}
```

## Expansion records

The compiler records active expansions on a stack, so a macro can be expanded inside another. Each record holds the block that contains the macro call, and the compiler consults the records to find the scope of a declaration.[13][14][15]

Expanding a macro yields a syntax tree in which one scope binds the parameters to the arguments, and a second scope holds the macro body.[16]

## Hygiene

### Confinement

Macros are hygienic. Names local to a macro are confined to it, so they cannot clash with names at the call site. A value used inside a macro is hidden from code outside it, including code the macro inserts.[17][18][19]

### Name lookup

A name lookup in a macro body traverses the macro's enclosing scopes and then the global scope, so a macro body cannot refer to variables at the call site. A macro declared inside a procedure can refer to variables of that procedure's scope.[20][21]

### Calling context and insertion

While a macro's code runs, it is linked both to the macro and to the procedure that called it. Being called from a scope gives the macro no access to that scope: it needs a backtick or `#scope_caller`. By default, an ordinary `#insert` in a macro does not bind identifiers to names in a parent scope.[22][23][24]

### Return

Expanding a macro opens a separate scope, so a `return` in the macro body leaves only the macro. To leave the procedure that called the macro, write `return,invoker`. The older form `` `return `` still works and is deprecated.[25][26]

## Exports

### Nested visibility

Without an export, a declaration in a nested macro cannot be seen from the procedure that called the outer one. A macro can export a declaration into the scope that encloses it.[27][28]

### Export names

A backticked declaration such as `it_index` stays exported when it is written several blocks deep inside the macro. A `for` loop may give the exported `it` and `it_index` new names. Names that should be reachable from outside a macro are written with a backtick, and an export cannot be sent past the immediate caller.[29][30][31]

[1]: @jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs 1:55:09
[2]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:10:46
[3]: @lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation 0:27:55
[4]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:17:53
[5]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 2:54:56
[6]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go 0:40:08
[7]: @jblow-2019-08-18-compiler-q-macros-iteration 0:37:55
[8]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 0:44:10
[9]: @jblow-stream-2021-03-22-making-gains 2:25:25
[10]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:19:40
[11]: @jblow-stream-2023-07-08-compilerino 1:32:56
[12]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 1:51:01
[13]: @jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal 3:29:38
[14]: @jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal 2:51:08
[15]: @jblow-stream-2019-09-04-compiler-pro-gramming-mt6es5ecxtc 0:18:14
[16]: @jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal 1:08:47
[17]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 0:12:13
[18]: @jblow-2019-08-18-compiler-demo-macros-iteration 0:17:06
[19]: @jblow-stream-2021-03-22-compiler-fixnado 2:48:31
[20]: @jblow-2023-03-14-compiler-q-march-4-2023 0:28:11
[21]: @jblow-2023-03-14-compiler-q-march-4-2023 0:29:32
[22]: @jblow-stream-2021-03-21-compiler-attacc-bacc-end-4 0:22:21
[23]: @valigo-2025-10-22-advanced-jai-metaprogramming 0:12:44
[24]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 0:23:40
[25]: @valigo-2025-01-17-releasing-else-return-macros-today 4:08:44
[26]: @tsoding-daily-2026-07-10-making-adaptable-music-player 1:15:10
[27]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 3:04:55
[28]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:52:55
[29]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:51:53
[30]: @valigo-2025-10-19-test-runner-from-scratch-advanced 2:39:00
[31]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 3:05:47
