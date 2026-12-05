# Macros

Macros and `#expand`: declarations, parameters, arguments and return.

## Declaration

A macro and a function have the same declaration syntax. A macro is declared by adding the `#expand` directive, which marks the procedure for macro expansion, after the parameter list, or after the return type when one is written. The example below shows a macro with an empty parameter list and a `bool` return type. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:15:08] [@tsoding-daily-2026-09-15-reusable-undo-system-tsoding, 0:10:18] [@jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza, 2:33:51]

```jai
UsePersistentInanimates :: () -> bool #expand (
```

A call to a `#expand` procedure places the procedure's body at the place of the call. A parameter of type `Code` carries code from the call, and the expansion puts that code into the body. The next example declares a macro with an array parameter, a `Code` body parameter and a flags parameter, and shows `#expand` placed before a block body. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 2:27:25] [@jblow-stream-rescuing-sidney-coleman-from-purgatory-3, 0:23:00] [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 2:55:03]

```jai
every_other :: (array: *[] $T, body: Code, flags: For_Flags) #expand {
```

Macro parameters can be declared with type `reg`, and a macro containing `#asm` code can accept register values as arguments that pass through the call. The following declaration takes a `reg` parameter and a `_reg` parameter. [@jblow-stream-2022-01-01-making-value-people, 3:10:40] [@jblow-stream-2022-01-01-making-value-people, 3:20:00]

```jai
add_regs :: (c: reg, d: _reg) #expand f
```

## Expansion

Macros operate on syntax trees, not on text, and are processed during compilation rather than in a preprocessor pass. Macro input is parsed code, and type checking has not been applied to it yet. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 0:23:18] [@jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source, 0:14:24] [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 1:03:44] [@jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source, 0:14:18]

A macro is expanded at each place where it is called. The compiler copies the nodes of the macro body's syntax tree into the calling function. Each expansion is produced anew, so repeated uses are not shared the way polymorphic function instances are. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:44:30] [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 1:29:10] [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:37:50] [@absolute-bajoding-2026-11-19-computers-dont-need-line-numbers-humans, 0:04:53] [@jblow-2019-08-18-compiler-q-macros-iteration, 0:28:35] [@jblow-stream-2019-09-04-compiler-pro-gramming, 0:08:21]

Two uses of one macro within a function produce two separate expansions. Each expansion is pasted into the caller, so frequent use enlarges the calling function. Expansion does not depend on an inliner to get its performance. Macros currently propagate constants. [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 1:32:09] [@x-2020-03-04-1235036007092764672] [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 1:39:16] [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 3:45:10]

Macros are handled during compilation, and a macro never runs as a procedure at runtime. A macro is called with the syntax of a procedure, but it manipulates its arguments symbolically. [@jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae, 4:38:15] [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-4, 0:23:35]

Macros may execute code at compile time, merge what that produces, and place the outcome into the program. A macro changes code by reinserting newly generated code rather than rewriting text. The code a macro inserts may be chosen by arbitrary compile-time execution. Macro code can inspect and modify syntax tree nodes with ordinary Jai code and the compiler's own data structures. [@wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai, 0:33:07] [@jblow-stream-2025-02-21-thinking-about-macros-how-they-currently, 0:07:47] [@wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai, 0:15:47] [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 2:13:50]

## Parameters and arguments

An identifier passed to a macro is evaluated, and the result is the procedure it names. The name itself cannot be recovered as text from that argument by itself. A macro is not a runtime expression: it cannot be given to a function as a runtime argument, and it cannot be stored in a variable. A procedure declared with `#expand` can be passed as an argument through a parameter that is a compile-time constant. [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 1:03:11] [@reddit-2022-08-20-some-new-questions-about-jai-il2z0dj]

Each argument is bound to its expression by a scope that the expansion inserts. Parameters are substituted directly, so a macro that accepts general expressions should wrap them in parentheses. A procedure call passed to a macro that accepts code is received as a code node without a `code` prefix. [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:39:48] [@jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff-dnzhzhzrjq8, 2:01:11] [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 2:11:40]

A macro can receive code as an argument and change it by running compile-time code. Placing a `$` before a macro name is unnecessary and leaves the result unchanged. The arguments of a macro are polymorphic automatically. [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 2:17:03] [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:35:16] [@jblow-2019-08-18-compiler-demo-macros-iteration, 0:43:26]

## Scope

A macro is hygienic: identifiers declared in it are placed in a separate namespace, so the variables it declares do not affect the calling site. Names written inside a macro body follow lexical scope, so a same-named identifier at the call site is unaffected. A macro must list the identifiers it exports to an enclosing scope. [@wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai, 0:14:46] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:36:05] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:30:31]

A macro body is inserted at the call site, so it can refer to variables of the calling scope. The language provides mechanisms for a macro to read local variables of the calling site. [@tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai, 0:47:22] [@tsoding-daily-2025-07-19-jai-meta-programming-wild, 0:55:59] [@wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai, 0:14:57]

A macro declared within a function gets access to variables in that function's enclosing scope, in a hygienic way. A macro expanded inside a procedure can reach the variables that belong to that procedure. Macros have local scopes of their own. [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 0:29:42] [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 2:35:51] [@jblow-stream-2021-11-14-pre-dinner-compiler-fixing, 1:26:51]

A type declared inside a macro is not usable outside that macro. A macro cannot shadow a declaration that the current context has received earlier. [@jblow-stream-2021-03-25-bugsnax-from-mailbag, 0:16:04] [@kevin-finn-2021-08-02-experimenting-before-after-hooks-writing-specs, 0:41:43]

## Statements and directives

Statements in a macro body are inserted at the call site and are not placed in a separate procedure body. Macros may invoke other macros. Within a macro body, `return` transfers control to the end of the expansion rather than leaving the enclosing function. A macro can return values as a procedure does, and it can also change the code of the enclosing procedure. A macro may refer to the current procedure from the code it expands. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:34:15] [@jblow-2019-08-18-compiler-demo-macros-iteration, 1:23:13] [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 0:47:42] [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:32:46] [@tsoding-daily-2026-08-19-frequency-modulation-dimooper-ii-ep-04, 0:34:58]

A `#run` directive inside a macro is not executed until expansion places it into a function body. Each expansion of the macro runs its `#run` directive once. The compiler handles some cases of circular dependencies that involve `#run` directives inside macros. An import written within a macro is handled by the compiler. Macros can also be baked by the compiler. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:17:18] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:17:29] [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 1:40:21] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:30:03] [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 2:53:35]

## Recursion

A macro cannot recurse without bound, because its expansion would be infinite. Recursive expansion is permitted only when it is compile-time recursion whose expansion is bounded. [@jblow-2019-08-18-compiler-q-macros-iteration, 0:47:24]

## Overloading and order

A macro can be overloaded together with functions, and a call may bind to a macro or a function when both are overloads. Declaration order does not constrain macros. [@wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai, 0:15:28] [@jblow-2019-08-18-compiler-demo-macros-iteration, 0:18:55]

## Restrictions and errors

Declaring a macro as foreign is an error. A call to a non-constant macro is rejected with a compile error. Certain positions cannot hold macros under the structured macro model. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:31:27] [@tsoding-daily-2025-07-19-jai-meta-programming-wild, 0:56:36] [@jblow-stream-2023-09-01-morning-compiler, 0:18:07]
