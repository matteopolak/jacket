# Backticks

The backtick in macros, which names or acts in the caller's scope.

## Form

A backtick may precede an identifier or one of the keywords `defer`, `return`, `operator` and `push_context`. Two consecutive backticks are a parse error. The `Jai_Lexer` module marks a backticked token with `ident_is_backticked`.[1][2]

## Outside macros

Outside a macro, a backtick has nothing to refer to, and using one there is an error.[3][4]

## Name resolution in macros

Within a macro, a backticked name is looked up in the scope where the macro is called, skipping the macro's own block, so it can name a variable of the caller.[5][6][7][8][9]

## Declarations in macros

Within a macro, a backticked declaration defines its variable in the scope of the caller, and the variable lives on the stack of the macro's caller.[10][11]

```jai
`negation := -value;
```

## Exported names

A backticked declaration reaches one level outward: from a macro called by another macro, it is visible in the outer macro and not beyond it. This lets a hygienic macro show a value to the code around it, including code inserted at that site.[12][13][14]

## Loops

In a `for` expansion, a backticked declaration goes into the loop's scope, where the loop body sees it, under the name the loop gives it if the loop renames it.[15][16]

## Push context

A backtick on `push_context` makes the push apply to the caller's context. A backticked `push_context` used outside a macro produces an error.[17][18]

## Errors

A backtick before any other keyword is an error.[1]

## Deprecation

The backtick is being deprecated. Write `return,invoker` for `` `return ``. In place of `` `defer ``, `` `push_context,defer_pop `` and `` `name ``, declare a macro parameter `caller := #scope_caller` and write `defer,scope(caller)`, `push_context,defer_pop(caller)` and `caller.name`.[19]

[1]: @jblow-stream-2023-07-27-weekend-project-lexer 2:01:22
[2]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:19:39
[3]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:44:21
[4]: @jblow-2019-08-18-compiler-q-macros-iteration 0:10:55
[5]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:19:44
[6]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:43:37
[7]: @jblow-2019-08-18-compiler-demo-macros-iteration 0:25:56
[8]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go 0:57:49
[9]: @jblow-2023-03-14-compiler-q-march-4-2023 0:28:36
[10]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:50:56
[11]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:51:48
[12]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:13:08
[13]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 3:05:10
[14]: @jblow-stream-2020-06-22-programming-compiler-stuff 2:23:50
[15]: @jblow-stream-2019-09-04-compiler-pro-gramming 1:11:11
[16]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid 2:40:26
[17]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso 2:25:05
[18]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso 2:42:13
[19]: @corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel
