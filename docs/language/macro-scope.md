# Macro expansion and scope

How a macro call is expanded, where its names resolve and what it can see or export.

## Macro calls and expansion

### Form and expansion

A macro call has the form of a function call, but expansion copies the macro's code and places it at the call site rather than performing a call. A call whose target is a constant procedure is expanded like a macro. [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 1:55:09] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:10:46] [@lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation, 0:27:55] [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 0:25:47]

### Repetition and pipeline stage

Each use of a macro is expanded separately, whereas polymorphic procedure instances with the same type arguments are merged into one. A macro expansion may itself contain macros. The compiler handles macros no earlier than the type checker stage of its pipeline. A metaprogram gives access to the expanded code of a macro for inspection. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:17:53] [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:54:56] [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 0:40:08] [@jblow-2019-08-18-compiler-q-macros-iteration, 0:37:55]

## Arguments and declarations

### Arguments

The macro receives the body of the expansion as an argument and is responsible for placing that body back into the result. A macro can take varargs. The `expand` form substitutes a function body as a macro with its own scope, and backticks let the body refer to names outside that scope. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 0:44:10] [@jblow-stream-2021-03-22-making-gains, 2:25:25] [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:19:40]

### Declarations

A macro may run and place declarations before they enter the scope, and their entry into the scope is deferred until they are inferred. The example below shows a macro whose body declares a member of type `Thing` and prints it. [@jblow-stream-2023-07-08-compilerino, 1:32:56] [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 1:51:01]

```jai
InsertMember :: () #expand {
    thing: Thing;
    print("%\n", thing);
}
```

## Expansion blocks and scope

### Records and blocks

Active macro expansions are recorded on a stack that may hold several entries. Expansion sets up a hidden expansion block within the location being expanded. For an expansion record, the associated block is the block that contains the macro call. The compiler also keeps an array of these records and consults it when determining the target scope of a declaration. [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 3:29:38] [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 2:51:08] [@jblow-stream-2019-09-04-compiler-pro-gramming-mt6es5ecxtc, 0:18:14]

### Syntax tree and block stack

Expanding a macro yields a syntax tree in which one scope binds the macro's arguments to the values that were passed, and a second scope holds the macro body. Expanding `each` skips pushing a block on the block stack, so some of its code lands in the parent function scope. [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 1:08:47] [@jblow-2023-03-14-compiler-q-march-4-2023, 0:26:09] [@jblow-stream-2019-10-01-compiler-programming-better-error-messages, 4:09:47]

### Moved statements

Statements taken from one scope can be moved into the scope that surrounds it during expansion, after which the first scope might no longer exist on the following pass. A macro that appears in those statements is not expanded in the original scope. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 1:35:24] [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 1:35:47]

## Hygiene

### Confinement

Jai macros observe scope rules and apply hygiene. Names local to a macro are confined to it, so they cannot clash with names at the call site. A value used inside a hygienic macro is hidden from code outside the macro, including code the macro inserts. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:12:13] [@jblow-2019-08-18-compiler-demo-macros-iteration, 0:17:06] [@jblow-stream-2021-03-22-compiler-fixnado, 2:48:31]

Under hygiene, the scope that owns a variable can differ from the place where it was introduced. A variable's storage location cannot be determined from its scope alone. [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 2:11:03] [@jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source, 0:09:57]

### Name lookup

A name lookup in a macro body traverses the enclosing scopes and then reaches the global scope. As a result, a macro body cannot refer to variables at the calling site. A macro declared inside a function can refer hygienically to variables from that function's enclosing scope. [@jblow-2023-03-14-compiler-q-march-4-2023, 0:28:11] [@jblow-2023-03-14-compiler-q-march-4-2023, 0:29:32]

### Calling context and insertion

While a hygienic macro executes, its code is linked both to the macro and to the function that invokes it. A calling context is available from inside a macro, and it gives no access to the surrounding scope of the caller. Inserted code in a macro scope does not have access to every function of the surrounding program. By default, an ordinary `insert` in a macro does not bind identifiers to names in a parent scope. A few constructs place code into a namespace without hygiene, which is an exception to the hygiene rule. [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-4, 0:22:21] [@valigo-2025-10-22-advanced-jai-metaprogramming, 0:12:44] [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 2:50:05] [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 0:23:40] [@jblow-stream-2021-03-22-compiler-fixnado, 2:48:43]

### Macro scope

A macro's scope holds its own names and is transparent to defers. When a macro is scoped, it may refer to identifiers in an enclosing scope while its contents remain confined. Expanding a macro opens a separate scope, so a `return` in the macro body leaves only the macro. To leave the procedure that called the macro, write `return,invoker`; the older form `` `return `` still works but is deprecated. [@jblow-2019-08-18-compiler-demo-macros-iteration, 0:28:00] [@valigo-2025-01-17-releasing-else-return-macros-today, 4:08:44] [@tsoding-daily-2026-07-10-making-adaptable-music-player, 1:15:10]

## Exports

### Nested visibility

Without export, a declaration in a nested macro cannot be seen from the main procedure. A symbol can be exported outward across several levels of nested macro expansion. Declarations produced inside a macro may be exported into the scope that encloses it. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 3:04:55] [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 0:47:32] [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:52:55]

### Export names

A declaration such as `it_index` stays exported when it is declared several scopes inside the macro. The `for` form may give exported `it` or `it_index` declarations new names. Identifiers that should be reachable from outside a macro are written in backticks. Explicit export of a macro name up to the main procedure is not supported. [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:51:53] [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:39:00] [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 3:05:47]
