# Macros

A macro is a procedure marked `#expand`, whose body is expanded where it is called.

[Expansion and scope](macro-scope.md), [scope values](scope-values.md), [backticks](backticks.md) and [code values](code-values.md) have their own pages.

## Declaration

A macro is a procedure whose declaration carries the `#expand` directive, written after the parameter list, and after the return type when the procedure has one. The body of such a procedure is expanded at the call site of each use.[1][2][3] A macro with an empty parameter list places the directive after the parentheses.[4][2]

```jai
test :: () #expand {
    // ...
}
```

With a return type, the directive follows it.[5]

```jai
is_ready :: () -> bool #expand {
    return ready_state != .NOT_READY;
}
```

A macro declared at file scope can be called from code written before its declaration, as with any other file-scope declaration.[6]

## Calls

A macro call uses procedure-call syntax; it is not a token-level syntax extension. An argument that goes to a `Code` parameter is cast implicitly to `Code`, and the distance of that cast counts toward overload priority.[7][8] A call to a macro that returns a value is an expression, and it can be the condition of an `if`.[9]

## Parameters and arguments

A parameter of type `Code` receives the code supplied as its argument, and the expansion uses that code. A declaration may combine a `Code` parameter with other typed parameters.[10][3]

A parameter may be polymorphic, and each expansion binds every parameter to its supplied expression, inside a scope that contains the macro body.[11][12][13][14][15] In a varargs list, every argument has the same type unless the type is `Any`.[13][14][15]

Passing an identifier evaluates it, so passing a procedure's name gives the procedure and not the name as a string. To give code rather than a value, pass it to a `Code` parameter, where the `#code` prefix may be omitted for a procedure call.[16][17]

A macro body reaches a variable of its caller only through a backtick or a `Scope`.[13][14][15]

## Passing macros to procedures

A macro may be given to a procedure as an argument when the procedure's parameter is a compile-time constant, as `add2` is given to `foo` here.[18][19][20]

```jai
foo :: ($f: (u32) -> u32, a: u32) -> u32 { return f(f(a)); }
add2 :: (a: u32) -> u32 #expand { return a + 2; }

result := foo(add2, 0);
```

## Expansion

Each use of a macro is expanded separately at its call site, unlike the instances of a polymorphic procedure, which are shared, so a macro used twice in one procedure produces two expansions.[21][22][23]

The statements of the body land at the call site rather than in a separate procedure, so frequent use increases the size of the calling procedure. A macro can move parts of its code into procedures to limit that growth.[24][25][26]

A macro is processed as an insertion of syntax tree nodes, not as text substitution: the compiler duplicates the nodes of the macro body and places them in the procedure that contains the call. The input to a macro is parsed code that has not yet been type checked, and ordinary Jai code can inspect and modify its syntax tree nodes.[27][28][29][30][31]

A macro body can contain an `if ==` case block or an `#import`. It can refer to the procedure that contains it, so the code it expands into can use that procedure.[32][33][34]

## Compile-time execution

A macro is expanded during compilation and is never called as a procedure at run time.[35][36]

A macro may run code at compile time, combine what that code produces and insert the result into the program, so arbitrary compile-time execution can determine which code a macro inserts. A macro that generates code reinserts the newly generated code, with no string rewriting.[37][38][39]

A `#run` directive inside a macro is not executed before the macro's expansion places it in a procedure body. It runs once for each expansion of the macro, at the place where it is inserted.[40][41][42]

## Overloading and recursion

A macro can be overloaded with other macros and with procedures, and call resolution selects one of them. A macro can call another macro, and it can be called before its declaration. A recursive macro must have a bounded expansion, because unbounded recursion would expand without end.[43][44][45][46][47][48]

## Return

A `return` statement inside a macro transfers control to the end of the macro and does not return from the enclosing procedure, so execution continues after the call.[49][50][51][52][53][54] A macro can return values as a procedure does, and it can return another macro, which must be applied during compilation.[49][50][51] [`return,invoker`](macro-scope.md#return) returns from the calling procedure.

A macro binds its named results as a procedure does: they start at their defaults, the body assigns them, and they are returned where no values are written. As in a procedure, a macro with results whose body can reach its end without a `return` draws a warning, and reaching that end stops the program.

## Restrictions and errors

Macros are not usable where a runtime value is needed: a macro cannot serve as a runtime argument to a procedure, and it cannot be stored in a variable.[18]

A macro can be declared at file scope or inside a procedure body. Declaring a macro `#foreign` is an error, and so is calling a macro that is not a compile-time constant.[55][56][57]

[1]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 0:10:08
[2]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 2:27:25
[3]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid 2:55:03
[4]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 1:15:08
[5]: @jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza 2:33:51
[6]: @jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source 0:13:46
[7]: @jblow-stream-2020-12-03-programming 2:03:46
[8]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:27:03
[9]: @goldhorizon/focal src/langs/xml.jai:458
[10]: @jblow-stream-rescuing-sidney-coleman-from-purgatory-3 0:23:00
[11]: @jblow-2019-08-18-compiler-demo-macros-iteration 0:43:26
[12]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:39:48
[13]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:19:30
[14]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 0:23:40
[15]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 1:02:25
[16]: @jblow-stream-2021-07-29-harvey-dent-can-we-trust-him 1:03:11
[17]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:11:40
[18]: @reddit-2022-08-20-some-new-questions-about-jai-il2z0dj
[19]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages 2:18:25
[20]: @reddit-2022-08-19-some-new-questions-about-jai-ikxsnux
[21]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 0:44:30
[22]: @jblow-2019-08-18-compiler-q-macros-iteration 0:28:35
[23]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy 1:32:09
[24]: @absolute-bajoding-2026-11-19-computers-dont-need-line-numbers-humans 0:04:53
[25]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:34:15
[26]: @x-2020-03-04-1235036007092764672
[27]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:37:50
[28]: @jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal 1:29:10
[29]: @jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source 0:14:18
[30]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:13:50
[31]: @jblow-stream-2019-09-04-compiler-pro-gramming 0:08:21
[32]: @jblow-stream-2020-12-03-programming 2:04:25
[33]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 1:30:03
[34]: @tsoding-daily-2026-08-19-frequency-modulation-dimooper-ii-ep-04 0:34:58
[35]: @jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae 4:38:15
[36]: @jblow-stream-2021-03-21-compiler-attacc-bacc-end-4 0:23:35
[37]: @wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai 0:33:07
[38]: @jblow-stream-2025-02-21-thinking-about-macros-how-they-currently 0:07:47
[39]: @wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai 0:15:47
[40]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:17:18
[41]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:17:29
[42]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:17:21
[43]: @wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai 0:15:28
[44]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:37:57
[45]: @jblow-2019-08-18-compiler-demo-macros-iteration 1:23:13
[46]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:37:54
[47]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:36:42
[48]: @jblow-2019-08-18-compiler-q-macros-iteration 0:47:24
[49]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy 0:47:42
[50]: @wookash-podcast-2026-04-22-valigos-cursed-jai-macros 0:32:46
[51]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:49:44
[52]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 4:20:45
[53]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:36:04
[54]: @corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel
[55]: @raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation 5:13:10
[56]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:31:27
[57]: @tsoding-daily-2025-07-19-jai-meta-programming-wild 0:56:36
