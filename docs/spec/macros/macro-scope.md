# Macro expansion and scope

How a macro call is expanded, where its names resolve and what it can see or export.

## Macro calls and expansion

### Form and expansion

A macro call has the form of a procedure call, but expansion copies the macro's code and places it at the call site rather than performing a call.[1][2][3]

### Repetition

Each use of a macro is expanded separately, whereas polymorphic procedure instances with the same type arguments are merged into one. A macro expansion may itself contain macros.[4][5]

## Arguments and declarations

### Arguments

A `for` expansion receives the loop body as a `Code` argument and places it with `#insert`. A macro can take varargs. `#expand` turns a procedure body into a macro with its own scope, and the body refers to names outside that scope through backticks or a `Scope`.[6][7][8]

### Declarations

A declaration that a macro puts into an outer scope is added to that scope when the declaration is inferred, which is later than the expansion of the macro.[9]

A macro used in a struct body can add a member to the struct with a backticked declaration.[10]

## Hygiene

### Confinement

Macros are hygienic. Names local to a macro are confined to it, so they cannot clash with names at the call site. A value used inside a macro is hidden from code outside it, including code the macro inserts.[11][12][13]

### Name lookup

A name lookup in a macro body traverses the macro's enclosing scopes and then the global scope, so a macro body cannot refer to variables at the call site. A macro declared inside a procedure can refer to variables of that procedure's scope.[14][15]

### Calling context

Being called from a scope gives the macro no access to that scope: it needs a backtick or `#scope_caller`.[16][17]

### Return

A `return` in the macro body leaves only the macro. To return from the procedure that called the macro, write `return,invoker`. The older form `` `return `` is deprecated.[18][19]

## Exports

### Nested visibility

Without an export, a declaration in a nested macro cannot be seen from the procedure that called the outer one. A macro can export a declaration into the scope that encloses it.[20][21]

### Export names

A backticked declaration such as `it_index` stays exported when it is written several blocks deep inside the macro. A `for` loop may give the exported `it` and `it_index` new names. Names that should be reachable from outside a macro are written with a backtick, and an export cannot be sent past the immediate caller.[22][23][24]

## Extensions

[Error and warning extensions](../extensions/errors-extensions.md): what is rejected in a macro used in a struct body.

[1]: @jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs 1:55:09
[2]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:10:46
[3]: @lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation 0:27:55
[4]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:17:53
[5]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 2:54:56
[6]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 0:44:10
[7]: @jblow-stream-2021-03-22-making-gains 2:25:25
[8]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:19:40
[9]: @jblow-stream-2023-07-08-compilerino 1:32:56
[10]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 1:51:01
[11]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 0:12:13
[12]: @jblow-2019-08-18-compiler-demo-macros-iteration 0:17:06
[13]: @jblow-stream-2021-03-22-compiler-fixnado 2:48:31
[14]: @jblow-2023-03-14-compiler-q-march-4-2023 0:28:11
[15]: @jblow-2023-03-14-compiler-q-march-4-2023 0:29:32
[16]: @valigo-2025-10-22-advanced-jai-metaprogramming 0:12:44
[17]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 0:23:40
[18]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 4:20:45
[19]: @corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel
[20]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 3:04:55
[21]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:52:55
[22]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:51:53
[23]: @valigo-2025-10-19-test-runner-from-scratch-advanced 2:39:00
[24]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 3:05:47
