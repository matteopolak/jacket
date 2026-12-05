# Macro expansion and scope

How a macro call is expanded, where its names resolve and what it can see or export.

## Macro calls

A macro call looks like a procedure call, but it places code into the program rather than making a call. [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 1:55:09]

Calls to a constant procedure are expanded as macros. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 0:25:47]

Macros are not available before the type checker stage of the compiler pipeline. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 0:40:08]

## Expansion

Expansion is performed by copying code and pasting it, and the result becomes part of the compiled program. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:10:46] [@lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation, 0:27:55]

Each use of a macro is expanded separately, while polymorphic procedure instances that have identical type arguments are shared. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:17:53]

A metaprogram can inspect the code that an expansion produces. [@jblow-2019-08-18-compiler-q-macros-iteration, 0:37:55]

A macro can be stepped into with a breakpoint, as if it were normal code. [@valigo-2026-01-27-worst-thing-about-writing-c, 0:18:21]

### Arguments and nesting

An expansion may itself contain macros. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:54:56]

Macros can take varargs. [@jblow-stream-2021-03-22-making-gains, 2:25:25]

A body of code passed to a macro is a macro argument, and the macro inserts it back into the expansion. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 0:44:10]

## Declarations inserted by macros

A macro can run and insert declarations, which join the scope only later, once they are inferred. [@jblow-stream-2023-07-08-compilerino, 1:32:56]

A macro can insert a member into a struct, and the instance can then be printed. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 1:51:01]

```jai
InsertMember :: () #expand
thing: Thing;
print("%\n", thing);
```

## Scope

### Expansion scope

The `expand` form turns a function body into a macro that owns its scope, and backticks let it interact with names outside that scope. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:19:40]

An expansion is a syntax tree that holds a scope binding the arguments to the values passed, and a separate scope for the body. [@jblow-2023-03-14-compiler-q-march-4-2023, 0:26:09]

A macro's scope holds its own names, and defers are transparent to it. [@jblow-2019-08-18-compiler-demo-macros-iteration, 0:28:00]

An expansion creates its own scope, so a return written inside a macro returns from the outer scope unless the return is inserted with a backslash. [@tsoding-daily-2026-07-10-making-adaptable-music-player, 1:15:10]

Code placed into the scope of a macro cannot reach all functions of the surrounding program. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 2:50:05]

A plain `insert` inside a macro does not resolve identifiers in a parent scope by default. [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 0:23:40]

### Expansion stack

The compiler keeps active macro expansions in a stack, which can hold more than one expansion, and it consults them when choosing the target scope of a declaration. [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 3:29:38] [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 1:08:47]

A macro expansion record refers to the block that encloses the call. [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 2:51:08]

Expansion can insert statements into the surrounding scope, after which the original scope may not exist on the next pass. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 1:35:24]

Once pasted statements land in the surrounding scope, a macro within them is not expanded in the original scope. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 1:35:47]

### Name lookup

Name lookup in a macro body checks the enclosing scopes and then the global scope, so variables at the calling site are not visible. [@jblow-2023-03-14-compiler-q-march-4-2023, 0:28:11]

A macro declared within a function may use, hygienically, variables from that function's enclosing scope. [@jblow-2023-03-14-compiler-q-march-4-2023, 0:29:32]

A variable's owning scope can differ from the scope in which the variable was declared, so its storage location cannot be determined from its scope alone. [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 2:11:03] [@jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source, 0:09:57]

## Hygiene

Macros are hygienic, and they observe scope. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:12:13]

Names local to a macro are scoped so that they cannot clash with names at the call site. [@jblow-2019-08-18-compiler-demo-macros-iteration, 0:17:06]

Values used inside a hygienic macro cannot be seen by code outside it, including code the macro inserts. [@jblow-stream-2020-06-22-programming-compiler-stuff, 2:23:27]

Some macro constructs are an exception: they inject code into a namespace without hygiene. [@jblow-stream-2021-03-22-compiler-fixnado, 2:48:43]

While a hygienic macro executes, its code has two locations: the macro's own and that of the calling function. [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-4, 0:22:21]

Inside a macro, a calling context is accessible, but it does not expose the scope surrounding the caller. [@valigo-2025-10-22-advanced-jai-metaprogramming, 0:12:44]

## Exports

A macro can export declarations to its enclosing scope, and the `for` form can rename exported `it` and `it_index` declarations. [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:51:53]

A declaration can sit several scopes deep inside a macro and still be exported. [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:52:55]

A name declared in a nested macro stays invisible to the main procedure unless it is exported. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 3:04:55]

The expansion index lets a symbol be exported several levels outward. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 0:47:32]
