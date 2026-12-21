# Backticks

The backtick in macros, which names or acts in the caller's scope.

## Form

A backtick may precede an identifier or one of the keywords `defer`, `return`, `operator` and `push_context`. Two consecutive backticks have no defined meaning. For an accepted backticked identifier or keyword, the lexer sets `ident_is_backticked = true`.[1][2]

```jai
token->ident_is_backticked = true;
```

## Outside macros

Outside a macro, a backtick has nothing to refer to, and a backticked name there is an error. A backtick on `push_context` is covered below.[3][4]

## Name resolution in macros

Within a macro, a backticked name starts name lookup in the outer scope where the macro is applied, and a backticked macro-local variable refers to a variable in the enclosing scope. A backtick on an identifier sets its enclosing-scope pointer to the block containing the macro expansion, so lookup skips that block. A backtick on a variable in a macro overrides its normal scoping, so the variable's scope lies outside the macro.[5][6][7][8][9]

## Bypassing scoping and inserting values

A backtick in a macro can bypass ordinary scoping and grammar rules. A backtick before a value inserts that value into the outer scope.[10][11]

```jai
`something
```

## Declarations in macros

Within a macro, a backticked declaration defines its variable in the scope of the caller, and the variable lives on the stack of the macro's caller.[12][13]

```jai
`negation := -value;
```

## Exported names

A backticked name in generated macro code is exported into the surrounding scope and is available in the enclosing macro, and export currently reaches one level outward. In a hygienic macro, a backtick makes a macro value visible to outside code, including code inserted at the macro's use site.[14][15][16]

## Loops

In a `for` expansion, backticked code is inserted into the loop's current scope and can affect code outside the loop. In a `for` expansion, a backticked remapped name is available outside the expansion under that name.[17][18]

## Push context

A backtick on `push_context` makes the push apply to the caller's context. A backticked `push_context` used outside a macro produces an error.[19][20]

## Errors

A backtick before a keyword that cannot be backticked is a parse error. The compiler reports an error when a backticked declaration is not discarded.[1][21]

## Status

The backtick is being deprecated.[22]

[1]: @jblow-stream-2023-07-27-weekend-project-lexer 2:01:22
[2]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:19:39
[3]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:44:21
[4]: @jblow-2019-08-18-compiler-q-macros-iteration 0:10:55
[5]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:19:44
[6]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:43:37
[7]: @jblow-2019-08-18-compiler-demo-macros-iteration 0:25:56
[8]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go 0:57:49
[9]: @jblow-2023-03-14-compiler-q-march-4-2023 0:28:36
[10]: @jblow-stream-2025-02-26-delivering-value-people 2:42:34
[11]: @valigo-2025-10-22-advanced-jai-metaprogramming 1:25:47
[12]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:50:56
[13]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:51:48
[14]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:13:08
[15]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 3:05:10
[16]: @jblow-stream-2020-06-22-programming-compiler-stuff 2:23:50
[17]: @jblow-stream-2019-09-04-compiler-pro-gramming 1:11:11
[18]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid 2:40:26
[19]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso 2:25:05
[20]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso 2:42:13
[21]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 0:46:00
[22]: @corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel
