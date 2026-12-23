# Macros

Macros and `#expand`: declarations, parameters, arguments and return.

## Declaration

A macro is a procedure whose declaration carries the `#expand` directive. The directive is written after the parameter list, and after the return type when the procedure has one. The body of such a procedure is expanded at the call site of each use.[1][2][3]

A macro with an empty parameter list places the directive after the parentheses. The declaration below shows this form.[4][2]

```jai
test :: () #expand {
    // ...
}
```

With a return type, the directive follows it, as the declaration below shows.[5]

```jai
is_ready :: () -> bool #expand {
    return ready_state != .NOT_READY;
}
```

## Parameters and arguments

A parameter of type `Code` receives the code supplied as its argument, and the expansion uses that code. A declaration may combine a `Code` parameter with other typed parameters.[6][3]

A parameter may be polymorphic. Each expansion binds every parameter to its supplied expression, inside a scope that contains the macro body.[7][8]

Passing an identifier evaluates it, so passing a procedure's name gives the procedure and not the name as a string. To give code rather than a value, pass it to a `Code` parameter, where the `#code` prefix may be omitted for a procedure call.[9][10]

A procedure declared with `#expand` can be supplied as an argument through a compile-time constant parameter. The example below passes `add2` to `foo` in this way.[11]

```jai
foo :: ($f: (u32) -> u32, a: u32) -> u32 { return f(f(a)); }
add2 :: (a: u32) -> u32 #expand { return a + 2; }

result := foo(add2, 0);
```

## Expansion

Each use of a macro is expanded separately at its call site, unlike the instances of a polymorphic procedure, which are shared. A macro used twice in one procedure therefore produces two expansions.[12][13][14]

The statements of the body land at the call site rather than in a separate procedure, so frequent use increases the size of the calling procedure. A macro can move parts of its code into procedures to limit that growth.[15][16][17]

A macro is processed as an insertion of syntax tree nodes, not as text substitution. The compiler duplicates the nodes of the macro body and places them in the procedure that contains the call. The input to a macro is parsed code that has not yet been type checked, and ordinary Jai code can inspect and modify its syntax tree nodes.[18][19][20][21][22]

A macro body can contain an `if ==` case block or an `#import`. It can refer to the procedure that contains it, so the code it expands into can use that procedure.[23][24][25]

## Compile-time execution

A macro is expanded during compilation and is never called as a procedure at run time.[26][27]

A macro may run code at compile time, combine what that code produces, and insert the result into the program. Arbitrary compile-time execution can determine which code a macro inserts. A macro that generates code reinserts the newly generated code, with no string rewriting.[28][29][30]

A `#run` directive inside a macro is not executed before the macro's expansion places it in a function body. It runs once for each expansion of the macro, at the place where it is inserted.[31][32][33]

## Overloading and recursion

A macro can be overloaded with other macros and with procedures, and call resolution selects one of them. A macro can call another macro, and it can be called before its declaration. A recursive macro must have a bounded expansion, because unbounded recursion would expand without end.[34][35][36][37][38][39]

## Scope and hygiene

Identifiers in a macro body are hygienic: they are scoped to the macro and do not collide with identically named identifiers at the call site. Temporary variables declared inside a macro are not visible outside it, so the caller can reuse those names.[40][41][42][43]

A macro declared inside a procedure can use variables of that procedure, and code passed to a macro keeps the scope it came from. A macro reads the local variables of its call site only through a backtick or a `Scope` parameter that defaults to `#scope_caller`.[44][45][46][47][48][49]

Identifiers declared inside a macro reach an enclosing scope only when the macro exports them with a backtick. A type declared in a macro cannot be used outside that macro.[50][51]

## Return

A `return` statement inside a macro transfers control to the end of the macro and does not return from the enclosing procedure. A macro can return values as a procedure does. A macro can return another macro, which must be applied during compilation.[52][53][54]

A macro binds its named results as a procedure does: they start at their defaults, the body assigns them, and they are returned where no values are written. As in a procedure, a macro with results whose body can reach its end without a `return` draws a warning, and reaching that end stops the program.

## Restrictions and errors

Macros are not usable where a runtime value is needed. A macro cannot serve as a runtime argument to a procedure, and it cannot be stored in a variable.[11]

A macro can be declared at file scope or inside a procedure body. Declaring a macro `#foreign` is an error, and so is calling a macro that is not a compile-time constant.[55][56][57]

[1]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 0:10:08
[2]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 2:27:25
[3]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid 2:55:03
[4]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 1:15:08
[5]: @jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza 2:33:51
[6]: @jblow-stream-rescuing-sidney-coleman-from-purgatory-3 0:23:00
[7]: @jblow-2019-08-18-compiler-demo-macros-iteration 0:43:26
[8]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:39:48
[9]: @jblow-stream-2021-07-29-harvey-dent-can-we-trust-him 1:03:11
[10]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:11:40
[11]: @reddit-2022-08-20-some-new-questions-about-jai-il2z0dj
[12]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 0:44:30
[13]: @jblow-2019-08-18-compiler-q-macros-iteration 0:28:35
[14]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy 1:32:09
[15]: @absolute-bajoding-2026-11-19-computers-dont-need-line-numbers-humans 0:04:53
[16]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:34:15
[17]: @x-2020-03-04-1235036007092764672
[18]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:37:50
[19]: @jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal 1:29:10
[20]: @jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source 0:14:18
[21]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:13:50
[22]: @jblow-stream-2019-09-04-compiler-pro-gramming 0:08:21
[23]: @jblow-stream-2020-12-03-programming 2:04:25
[24]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 1:30:03
[25]: @tsoding-daily-2026-08-19-frequency-modulation-dimooper-ii-ep-04 0:34:58
[26]: @jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae 4:38:15
[27]: @jblow-stream-2021-03-21-compiler-attacc-bacc-end-4 0:23:35
[28]: @wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai 0:33:07
[29]: @jblow-stream-2025-02-21-thinking-about-macros-how-they-currently 0:07:47
[30]: @wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai 0:15:47
[31]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:17:18
[32]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:17:29
[33]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:17:21
[34]: @wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai 0:15:28
[35]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:37:57
[36]: @jblow-2019-08-18-compiler-demo-macros-iteration 1:23:13
[37]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:37:54
[38]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:36:42
[39]: @jblow-2019-08-18-compiler-q-macros-iteration 0:47:24
[40]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:36:05
[41]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 3:04:52
[42]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:35:51
[43]: @jblow-stream-2019-09-04-compiler-pro-gramming 0:07:42
[44]: @tsoding-daily-2025-07-19-jai-meta-programming-wild 0:55:59
[45]: @tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai 0:47:22
[46]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:42:58
[47]: @jblow-stream-2021-11-14-pre-dinner-compiler-fixing 1:26:51
[48]: @wookash-podcast-2025-01-18-jonathan-blow-his-programming-language-jai 0:14:57
[49]: @x-2020-03-04-1235035675973390337
[50]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:30:31
[51]: @jblow-stream-2021-03-25-bugsnax-from-mailbag 0:16:04
[52]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy 0:47:42
[53]: @wookash-podcast-2026-04-22-valigos-cursed-jai-macros 0:32:46
[54]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:49:44
[55]: @raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation 5:13:10
[56]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:31:27
[57]: @tsoding-daily-2025-07-19-jai-meta-programming-wild 0:56:36
