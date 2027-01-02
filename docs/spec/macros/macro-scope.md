# Macro expansion and scope

A macro's names are its own: this page says where they resolve and what the macro can see or export.

## Macro calls and expansion

### Form and expansion

A macro call has the form of a procedure call, but expansion copies the macro's code and places it at the call site rather than performing a call.[1][2][3]

### Repetition

Each use of a macro is expanded separately, whereas polymorphic procedure instances with the same type arguments are merged into one. A macro expansion may itself contain macros.[4][5]

## Arguments and declarations

### Arguments

A `for` expansion receives the loop body as a `Code` argument and places it with `#insert`, and a macro can take varargs. `#expand` turns a procedure body into a macro with its own scope, and the body refers to names outside that scope through backticks or a `Scope`.[6][7][8]

### Declarations

A declaration that a macro puts into an outer scope is added to that scope when the declaration is inferred, which is later than the expansion of the macro.[9]

A macro used in a struct body can add a member to the struct with a backticked declaration.[10]

## Hygiene

### Confinement

Macros are hygienic: identifiers in a macro body are scoped to the macro and do not collide with identically named identifiers at the call site.[11][12][13][14][15][16][17] Temporary variables declared inside a macro are not visible outside it, so the caller can reuse those names.[14][15][16][17] A value used inside a macro is hidden from code outside it, including code the macro inserts.[11][12][13]

### Name lookup

A name lookup in a macro body traverses the macro's enclosing scopes and then the global scope, so a macro body cannot refer to variables at the call site. A macro declared inside a procedure can refer to variables of that procedure's scope, and code passed to a macro keeps the scope it came from.[18][19][20][21][22][23][24][25]

### Calling context

Being called from a scope gives the macro no access to that scope. It reads the local variables of its call site only through a [backtick](backticks.md) or a [`Scope`](scope-values.md) parameter that defaults to `#scope_caller`.[26][27][20][21][22][23][24][25]

### Return

A `return` in the macro body leaves only the macro. To return from the procedure that called the macro, write `return,invoker`. The older form `` `return `` is deprecated.[18][19][macro-calls:9][macro-calls:10][macro-calls:11]

## Exports

### Nested visibility

Identifiers declared inside a macro reach an enclosing scope only when the macro exports them with a backtick, and a type declared in a macro cannot be used outside that macro.[28][29] Without an export, a declaration in a nested macro cannot be seen from the procedure that called the outer one. A macro can export a declaration into the scope that encloses it.[30][31]

### Export names

A backticked declaration such as `it_index` stays exported when it is written several blocks deep inside the macro, and a `for` loop may give the exported `it` and `it_index` new names. Names that should be reachable from outside a macro are written with a backtick, and an export cannot be sent past the immediate caller.[32][33][34]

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
[14]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:36:05
[15]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 3:04:52
[16]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:35:51
[17]: @jblow-stream-2019-09-04-compiler-pro-gramming 0:07:42
[18]: @jblow-2023-03-14-compiler-q-march-4-2023 0:28:11
[19]: @jblow-2023-03-14-compiler-q-march-4-2023 0:29:32
[20]: @tsoding-daily-2025-07-19-jai-meta-programming-wild 0:55:59
[21]: @tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai 0:47:22
[22]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:42:58
[23]: @jblow-stream-2021-11-14-pre-dinner-compiler-fixing 1:26:51
[24]: @wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai 0:14:57
[25]: @x-2020-03-04-1235035675973390337
[26]: @valigo-2025-10-22-advanced-jai-metaprogramming 0:12:44
[27]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 0:23:40
[28]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:30:31
[29]: @jblow-stream-2021-03-25-bugsnax-from-mailbag 0:16:04
[30]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 3:04:55
[31]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:52:55
[32]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:51:53
[33]: @valigo-2025-10-19-test-runner-from-scratch-advanced 2:39:00
[34]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 3:05:47
