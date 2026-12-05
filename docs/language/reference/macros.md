# Macros

Macros and `#expand`: declarations, parameters, arguments and return.

## Declaration

### Form

The `#expand` directive turns a procedure declaration into a macro declaration, and a macro declaration uses the same syntax as a procedure declaration with `#expand` placed at its end. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:15:08] [@tsoding-daily-2026-09-15-reusable-undo-system-tsoding, 0:10:18] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:10:08]

The declaration below gives its body as a parenthesized expression. [@jblow-stream-2025-03-19-macrodata-refinement, 0:58:34]

```jai
to_u16 :: (f: float) -> u16 #expand (
clamp(cast(s32)(f * 65535), 0, 65535);
```

A braced block may also form the body of a macro declaration. [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 2:55:03]

## Parameters

### Code parameters

A macro parameter may have the type `Code`, and the body is expanded using the `Code` argument that the caller supplies. [@jblow-stream-2021-03-22-rescuing-sidney-coleman-from-purgatory-3, 0:23:00]

A `Code` parameter may appear after other parameters, as in the following declaration. [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 2:55:03]

```jai
every_other :: (array: *[] $T, body: Code, flags: For_Flags) #expand {
```

The body below reads the `type` of a `Code` parameter. [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 0:39:33]

```jai
g :: (c: Code) #expand (
:: c.type;
)
```

### Register parameters

A macro parameter may be typed `reg`, and the caller passes a register value for it. [@jblow-stream-2022-01-01-making-value-people, 3:20:00]

```jai
add_regs :: (c:reg, d:_reg) #expand f
#asm 1
add c, d;
```

### Argument handling

Macro arguments are automatically polymorphic. [@jblow-2019-08-18-compiler-demo-macros-iteration, 0:43:26]

A macro is called with procedure-call syntax, while the compiler manipulates its arguments symbolically. [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-4, 0:23:35]

The argument list is divided at commas into token sequences, and the arguments are not parsed as expressions. [@tsoding-daily-2025-11-28-i-streamed-programming-kick, 1:06:11]

Parentheses receive special treatment when commas are used to divide the arguments. [@tsoding-daily-2025-11-28-i-streamed-programming-kick, 1:06:55]

Parameters are substituted directly, so a macro that accepts general expressions should wrap them in parentheses. [@jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff-dnzhzhzrjq8, 2:01:11]

Passing an identifier yields the procedure it names, and the identifier's name is not available as a string through that argument alone. [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-dz61jrlgsnu, 1:03:11]

A parameter that takes code accepts a procedure call without a `code` prefix on the call. [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 2:11:40]

### Values passed to procedures

A macro call is not a runtime value, so it cannot be passed to a function or stored in a variable. [@reddit-2022-08-20-some-new-questions-about-jai-il2z0dj]

An `#expand` procedure may be passed as the argument for a compile-time constant procedure parameter. [@reddit-2022-08-20-some-new-questions-about-jai-il2z0dj]

The example below calls `foo` with `add2`. [@reddit-2022-08-20-some-new-questions-about-jai-il2z0dj]

```jai
foo :: ($f : (u32)->u32, a : u32) -> u32 { return f(f(a)); }
add2 :: (a : u32) -> u32 #expand { return a + 2; }
foo(add2, 0)
```

## Expansion

### Call sites

A macro is expanded at each call site, and expansion inserts syntax tree nodes into the caller rather than text. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:44:30] [@jblow-stream-2019-09-04-compiler-pro-gramming, 0:08:21] [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:37:50]

The statements of a macro body are inserted at the call site instead of being placed in a separate procedure body. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:34:15]

Each use of a macro produces its own expansion, and expansions are not shared the way instances of a polymorphic procedure are. [@jblow-2019-08-18-compiler-q-macros-iteration, 0:28:35] [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 1:32:09]

Expansion copies the macro body into each caller, so frequent use enlarges the calling procedure. [@x-2020-03-04-1235036007092764672]

Expansion wraps the body in a scope that binds each argument to the expression supplied for it. [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:39:48]

A procedure that calls a macro is compiled through a process different from the one used for an ordinary procedure. [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:37:20]

A `$` before a macro call is optional and leaves the result unchanged. [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:35:16]

### Calls between macros and procedures

A macro body may call another macro. [@jblow-2019-08-18-compiler-demo-macros-iteration, 1:23:13]

Macros can be overloaded with procedures, and call resolution selects either a macro or a procedure. [@wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai, 0:15:28] [@jblow-2019-08-18-compiler-demo-macros-iteration, 0:18:58]

A macro is not subject to any declaration-order constraint. [@jblow-2019-08-18-compiler-demo-macros-iteration, 0:18:55]

A macro can refer to the procedure into which it is expanded. [@tsoding-daily-2026-08-19-frequency-modulation-dimooper-ii-ep-04, 0:34:58]

### Syntax trees and code rewriting

Macro expansion works on syntax trees built from parsed code that has not yet been type checked. [@jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source, 0:14:24]

Macros can inspect and modify syntax nodes with ordinary Jai code and compiler-provided data structures. [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 2:13:50]

A macro may expand into a `switch` statement. [@jblow-stream-2020-12-03-programming, 2:04:25]

A macro may generate a string from an assertion expression. [@jblow-stream-2020-12-03-programming-lets-try-doing-stuff-over, 1:34:54]

A macro may take code as an argument and rewrite it using code that runs at compile time, and the rewritten code is reinserted into the program as code, not produced by a string rewrite. [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 2:17:03] [@wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai, 0:15:47]

## Scope and hygiene

Names declared inside a macro sit in a namespace of their own and are hidden from the caller, so the caller can declare names that match them. [@jblow-stream-2019-09-04-compiler-pro-gramming, 0:07:42] [@wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai, 0:14:46] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:36:05]

Temporary variables declared inside a macro are not visible outside it. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 3:04:52]

A name declared inside a macro reaches the enclosing scope only when the macro exports it explicitly. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:30:31]

A type declared inside a macro cannot be used outside that macro. [@jblow-stream-2021-03-25-bugsnax-from-mailbag, 0:16:04]

A macro may not shadow a declaration that is already in the current context. [@kevin-finn-2021-08-02-experimenting-before-after-hooks-writing-specs, 0:41:43]

A macro may be declared with local scope. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:38:02]

A macro defined inside a procedure can refer to variables of the enclosing scope of that procedure. [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 0:29:42]

The expansion inserts its statements into the surrounding code, so nested macro scopes are flattened into one level. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages, 0:19:00]

A macro body can reach variables of the calling scope. [@tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai, 0:47:22]

A backtick marks an identifier that is resolved in the calling procedure's scope. [@reddit-2026-05-25-whats-deal-jai-ontpgb6]

## Return

A `return` written in a macro body jumps to the end of the macro instead of returning from the enclosing procedure. [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 0:47:42]

A `return` written with a backtick returns from the procedure that called the macro. [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:32:59]

A macro can return a value, as a procedure does. [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:32:46]

A macro may return another macro, which must be applied at compile time. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:49:44]

A backtick placed on `defer` inside a macro runs the deferred statement at the end of the caller's scope. [@nuno-afonso-2020-01-29-joy-programming-jai-part-9-macros, 0:04:13]

## Compile-time execution

Compile-time execution inside a macro can decide which code is inserted, and the results are reinserted into the program. [@jblow-stream-2025-02-21-thinking-about-macros-how-they-currently, 0:07:47] [@wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai, 0:33:07]

A `#run` directive inside a macro body is not executed until the macro is expanded into a procedure body, and each expansion of a macro that contains `#run` causes that directive to execute once. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:17:18] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:17:29]

## Errors and restrictions

A macro cannot recurse without bound, because its expansion would never finish, so compile-time recursion is allowed only when it is bounded. [@jblow-2019-08-18-compiler-q-macros-iteration, 0:47:24]

A macro cannot be declared foreign, and a foreign macro is reported as an error. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:31:27]

Calling a non-constant macro is reported as an error. [@tsoding-daily-2025-07-19-jai-meta-programming-wild, 0:56:36]

A macro cannot be used in an imperative scope, but it can be used in a declarative scope such as the global scope. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 5:13:10] [@jblow-stream-2023-09-01-morning-compiler, 0:18:07]

Returning a large value from a macro is currently broken. [@jblow-stream-2025-10-03-compiler-chill-gyms4nfzwxg, 1:52:12]
