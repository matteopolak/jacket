# Macros

Macros and `#expand`: declarations, parameters, arguments and return.

## Declaration

A macro is a procedure whose declaration carries the `#expand` directive. The directive is written after the parameter list, and after the return type when the procedure has one. The body of such a procedure is expanded at the call site of each use. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:10:08] [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 2:27:25] [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 2:55:03]

A macro with an empty parameter list places the directive after the parentheses. The declaration below shows this form. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:15:08] [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 2:27:25]

```jai
test :: () #expand {
    // ...
}
```

A procedure with a `bool` return type may carry the directive after the arrow, and its body then returns a boolean value. The declaration below shows such a macro. [@jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza, 2:33:51]

```jai
is_ready :: () -> bool #expand {
    return ready_state != .NOT_READY;
}
```

## Parameters and arguments

A parameter of type `Code` receives the code supplied as its argument, and the expansion uses that code. A declaration may combine a `Code` parameter with other typed parameters. [@jblow-stream-rescuing-sidney-coleman-from-purgatory-3, 0:23:00] [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 2:55:03]

Macro parameters are polymorphic over the types of their arguments. Each expansion binds every parameter to its supplied expression, inside a scope that contains the macro body. [@jblow-2019-08-18-compiler-demo-macros-iteration, 0:43:26] [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:39:48]

Passing an identifier evaluates it and yields the procedure it names, so the argument alone gives no access to the identifier's name as a string. A procedure call can be given to a parameter that accepts code without a `code` prefix. Parentheses are handled specially when commas separate the arguments of a macro call. Parameters are substituted directly into the body, so a macro that accepts general expressions must parenthesize them. [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 1:03:11] [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 2:11:40] [@tsoding-daily-2025-11-28-i-streamed-programming-kick, 1:06:55] [@jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff-dnzhzhzrjq8, 2:01:11]

A parameter may be declared with the type `reg`, and it can then be passed a register value. The example below declares a `reg` parameter and a `_reg` parameter, and its `#asm` body uses both. [@jblow-stream-2022-01-01-making-value-people, 3:20:00]

```jai
add_regs :: (c: reg, d: _reg) #expand {
    #asm {
        add c, d;
    }
}
```

A procedure declared with `#expand` can be supplied as an argument through a compile-time constant parameter. The example below passes `add2` to `foo` in this way. [@reddit-2022-08-20-some-new-questions-about-jai-il2z0dj]

```jai
foo :: ($f: (u32) -> u32, a: u32) -> u32 { return f(f(a)); }
add2 :: (a: u32) -> u32 #expand { return a + 2; }

result := foo(add2, 0);
```

## Expansion

Each use of a macro is expanded separately at its call site, so expansions are not shared or deduplicated between uses, unlike instances of a polymorphic procedure. A macro used twice in one function therefore produces two distinct expansions. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:44:30] [@jblow-2019-08-18-compiler-q-macros-iteration, 0:28:35] [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 1:32:09]

The body is copied to each call site, and its statements land at that call site rather than in a separate procedure body. Because the body is copied into the caller, frequent use increases the size of the calling function. A macro can factor parts of its code into functions to limit that growth. [@absolute-bajoding-2026-11-19-computers-dont-need-line-numbers-humans, 0:04:53] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:34:15] [@x-2020-03-04-1235036007092764672]

A macro is processed as an insertion of syntax tree nodes, not as text substitution. The compiler duplicates the nodes of the macro body and places the duplicates in the function that contains the call. The input to a macro is parsed code that has not yet been type checked, and ordinary Jai code can inspect and modify its syntax tree nodes. [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:37:50] [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 1:29:10] [@jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source, 0:14:18] [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 2:13:50] [@jblow-stream-2019-09-04-compiler-pro-gramming, 0:08:21]

A macro can expand into a `switch` statement, and its body may contain an import, which the compiler processes. A macro can refer to the procedure that contains it, so the code it expands into can use that procedure. Placing `$` in front of a macro name is unnecessary and leaves the result unchanged. [@jblow-stream-2020-12-03-programming, 2:04:25] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:30:03] [@tsoding-daily-2026-08-19-frequency-modulation-dimooper-ii-ep-04, 0:34:58] [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:35:16]

## Compile-time execution

A macro is baked in during compilation and is never called as a procedure at runtime. A call to a macro has the form of a procedure call, but the macro manipulates its arguments symbolically. [@jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae, 4:38:15] [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-4, 0:23:35]

A macro may run code at compile time, combine what that code produces, and insert the result into the program. Arbitrary compile-time execution can determine which code a macro inserts. A macro that generates code reinserts the newly generated code, with no string rewriting. [@wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai, 0:33:07] [@jblow-stream-2025-02-21-thinking-about-macros-how-they-currently, 0:07:47] [@wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai, 0:15:47]

A `#run` directive inside a macro is not executed before the macro's expansion places it in a function body. It runs once for each expansion of the macro, at the place where it is inserted. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:17:18] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:17:29] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:17:21]

## Overloading and recursion

A macro can be overloaded with other macros and with functions, and call resolution selects either a macro or a function. A macro can call another macro. Macros have no declaration-order constraints. Compile-time recursion inside a macro is valid only when its expansion is bounded, because unbounded recursion would expand infinitely. [@wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai, 0:15:28] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:37:57] [@jblow-2019-08-18-compiler-demo-macros-iteration, 1:23:13] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:37:54] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:36:42] [@jblow-2019-08-18-compiler-q-macros-iteration, 0:47:24]

## Scope and hygiene

Identifiers in a macro body are hygienic: they are lexically scoped to the macro and do not collide with identically named identifiers at the call site. A macro's declarations live in a local scope of their own, so temporary variables declared inside a macro are not visible outside it. Symbols declared inside an expansion stay out of the caller's scope, so the caller can reuse those names. Nested macro scopes are flattened and do not persist as nested layers. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:36:05] [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 3:04:52] [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 2:35:51] [@jblow-stream-2019-09-04-compiler-pro-gramming, 0:07:42] [@jblow-stream-2019-10-01-compiler-programming-better-error-messages, 0:19:00]

A macro can read variables of the scope in which it expands, and a macro defined inside a procedure can use variables of the scope enclosing that procedure. Variables declared in a macro are scoped like variables in a function, while pasted code keeps the scope it came from. Mechanisms exist for a macro to read the local variables of its calling site. [@tsoding-daily-2025-07-19-jai-meta-programming-wild, 0:55:59] [@tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai, 0:47:22] [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:42:58] [@jblow-stream-2021-11-14-pre-dinner-compiler-fixing, 1:26:51] [@wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai, 0:14:57] [@x-2020-03-04-1235035675973390337]

Identifiers declared inside a macro reach an enclosing scope only when the macro names them as exports. A type declared in a macro cannot be used outside that macro. A macro cannot shadow a declaration that was already passed to the current context. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:30:31] [@jblow-stream-2021-03-25-bugsnax-from-mailbag, 0:16:04] [@kevin-finn-2021-08-02-experimenting-before-after-hooks-writing-specs, 0:41:43]

## Return

A `return` statement inside a macro transfers control to the end of the macro and does not return from the enclosing function. A macro can return values in the same way as a regular procedure, and it can also modify code outside itself. A macro can return another macro, and the returned macro must be applied during compilation. [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 0:47:42] [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:32:46] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:49:44]

## Restrictions and errors

Macros are not usable where a runtime value is needed. A macro cannot serve as a runtime argument to a procedure, and it cannot be stored in a variable. [@reddit-2022-08-20-some-new-questions-about-jai-il2z0dj]

A macro can be declared at file scope or inside a procedure body, and a macro declared in a procedure can use that procedure's variables. Declaring a macro `foreign` is an error. Calling a macro that is not a compile-time constant is an error. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 5:13:10] [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:31:27] [@tsoding-daily-2025-07-19-jai-meta-programming-wild, 0:56:36]
