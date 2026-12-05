# Backticks

The backtick in macros, which names or acts in the caller's scope.

## Syntax

A backtick may precede an identifier or one of the keywords `defer`, `return`, `operator` and `push_context`. [@jblow-stream-2023-07-27-weekend-project-lexer, 2:01:22] Two consecutive backticks have no defined meaning. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:19:39]

For an accepted backticked identifier or keyword, the lexer sets `ident_is_backticked = true`. [@jblow-stream-2023-07-27-weekend-project-lexer, 2:01:22]

```jai
token->ident_is_backticked = true;
```

## Outside macros

Outside a macro, a backtick has no meaning, and the compiler does not currently report an error for it. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:44:21] [@jblow-2019-08-18-compiler-q-macros-iteration, 0:10:55]

## Name resolution in macros

Within a macro, a backticked name starts name lookup in the outer scope where the macro is applied, and a backticked macro-local variable refers to a variable in the enclosing scope. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:19:44] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:43:37] [@jblow-2019-08-18-compiler-demo-macros-iteration, 0:25:56]

A backtick on an identifier sets its enclosing-scope pointer to the block containing the macro expansion, so lookup skips that block. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 0:57:49]

A backtick on a variable in a macro overrides its normal scoping, so the variable's scope lies outside the macro. [@jblow-2023-03-14-compiler-q-march-4-2023, 0:28:36]

A backtick before a value inserts that value into the outer scope. [@valigo-2025-10-22-advanced-jai-metaprogramming, 1:25:47]

```jai
`something
```

## Declarations in macros

Within a macro, a backticked declaration defines its variable in the scope of the caller, and the variable lives on the stack of the macro's caller. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:50:56] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:51:48]

```jai
`negation := -value;
```

## Exported names

A backticked name in generated macro code is exported into the surrounding scope and is available in the enclosing macro, and export currently reaches one level outward. [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 2:13:08] [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 3:05:10]

In a hygienic macro, a backtick makes a macro value visible to outside code, including code inserted at the macro's use site. [@jblow-stream-2020-06-22-programming-compiler-stuff, 2:23:50]

## Loops

In a `for` expansion, backticked code is inserted into the loop's current scope and can affect code outside the loop. [@jblow-stream-2019-09-04-compiler-pro-gramming, 1:11:11]

In a `for` expansion, a backticked remapped name is available outside the expansion under that name. [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 2:40:26]

## Push context

A backtick on `push_context` makes the push apply to the caller's context. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso, 2:25:05]

## Bypassing scoping

A backtick in a macro can bypass ordinary scoping and grammar rules. [@jblow-stream-2025-02-26-delivering-value-people, 2:42:34]

## Errors

A backtick before a keyword that cannot be backticked is a parse error. [@jblow-stream-2023-07-27-weekend-project-lexer, 2:01:22]

A backticked `push_context` used outside a macro produces an error. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso, 2:42:13]

The compiler reports an error when a backticked declaration is not discarded. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 0:46:00]

## Status

The backtick is being deprecated. [@corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel]
