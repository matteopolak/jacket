# defer

The `defer` statement and when deferred code runs.

## Syntax

The `defer` keyword is followed by one statement, which does not run where it is written. Any statement can be deferred, including a declaration, and a block can serve as the deferred statement. A deferred block may contain a `for` loop.[1][2][3][4]

A deferred statement can also be an expression such as `1 + 8`, or a compound assignment such as `range *= 2`. The example below defers an assignment to `doing_level_init`.[5][6][7]

```jai
defer doing_level_init = false;
```

A deferred statement can also be an `if` statement, since `if` is an ordinary statement and has no separate form with `defer`. The example below defers an `if` statement that calls `reset` when `do_reset` holds.[8][9]

```jai
defer if do_reset reset(builder);
```

## Scope and exit

The deferred statement runs once the current scope ends, and that scope may be a loop body or a block nested in a function body. `defer` applies at block level, not only at procedure level, so a block does not have to be wrapped in a function to use it.[10][11][12][13]

A deferred statement runs when its scope closes by any exit, including an early `return`. Leaving a block runs only those deferred statements that were reached before control left. The top-level scope of a function runs its deferred statements at function exit.[14][15][16]

### Early return

The deferred statement is executed ahead of the return performed by `or_return`, so a global variable may be changed first. The example below defers an assignment to a global and then uses `or_return`.[17]

```jai
defer global = 420
or_return sad
```

### Loop bodies

Code deferred within a loop body is tied to that body's scope, so it executes once for every pass through the body and not at the end of the enclosing function. A `defer` at the start of a loop body makes the counter advance even when `break` or `continue` leaves the body early. The example below shows that the increment runs after the `print` in each iteration.[18][19][20][21]

```jai
i:=0;
while true {
  defer i += 1;
  print("%, ", i);
}
```

## Execution order

Several deferred statements in the same scope run in the reverse of the order in which they were deferred, so the most recently deferred one runs first. Deferred statements of an inner scope run before those of the enclosing scope.[22][23][24][25]

## Evaluation

Variables referenced by a deferred statement are read at the time that statement executes. A `defer` does not copy the value of a variable when it is scheduled, and a `defer` expression is evaluated at runtime. Deferred code is emitted statically before the return instruction. The `defer` statement adds no runtime overhead.[26][27][28][29][30]

## Macros

A plain `defer` inside a macro belongs to the scope of the macro call, and its deferred statements must not run beyond the macro's own scope. The scope modifier attaches to `defer` as `defer,scope(...)`, which takes the `Scope` value `S` and places the deferred statement there, not in the macro's own scope.[31][32][33][34][35]

## Context

`push_context,defer_pop` pushes a context for the operation that follows it. With `defer_pop`, the new context stays in effect until the function ends, and then the previous context is restored. A scope can be named explicitly in `push_context,defer_pop(caller) expr;`, which pops the context when the scope `caller` closes. The example below uses this form with an initializer.[36][33]

```jai
push_context, defer_pop .{value = 333};
```

## Static if

A `defer` inside a `static if` branch is placed in the surrounding function and runs when that function ends. It does not belong to the scope of the branch.[37][38]

## Restrictions

### Placement in macros

A `defer` may appear only in the top-level statement list of a macro, and the compiler rejects a `defer` placed anywhere else in a macro.[39][40]

### Return

`defer return` is illegal. Placing `return` within the body of a `defer` is also illegal, and the compiler reports it as an error.[41][42][43]

[1]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 0:43:31
[2]: @jblow-2016-03-04-demo-code-modification 0:28:17
[3]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy 1:34:05
[4]: @jblow-2014-10-31-demo-base-language-compile-time-execution 0:24:33
[5]: @jblow-stream-rescuing-sidney-coleman-from-purgatory-3 1:05:11
[6]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 4:38:44
[7]: @jblow-stream-2020-01-08-morning-movement-debugging 0:05:09
[8]: @jblow-stream-2020-12-04-programming-oceananigans-8 1:07:03
[9]: @jblow-stream-2023-12-18-game-n-compiler 0:20:14
[10]: @valigo-2026-05-19-world-not-ready-jai 0:23:38
[11]: @valigo-2026-05-19-world-not-ready-jai 0:23:48
[12]: @reddit-2026-05-07-why-jai-wont-have-goto-okew7pz
[13]: @jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead 0:33:10
[14]: @raphael-luba-2026-05-14-compiler-bug-smashing-party-lq89ewxwmvk 0:42:13
[15]: @jblow-stream-2019-11-06-chillaxed-compiler-working-stream 0:53:37
[16]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings-d3gieebkau 0:36:54
[17]: @valigo-2025-01-17-releasing-else-return-macros-today 2:51:30
[18]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings-d3gieebkau 0:37:19
[19]: @steven-mccauley-2026-11-23-learning-jai-programming-episode-6 0:09:08
[20]: @steven-mccauley-2026-11-25-learning-jai-programming-episode-9 0:08:00
[21]: @reddit-2024-05-06-question-about-defer-from-newbie-l2tkjr2
[22]: @steven-mccauley-2026-11-23-learning-jai-programming-episode-6 0:08:31
[23]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:15:09
[24]: @jblow-2014-10-31-demo-base-language-compile-time-execution 0:24:51
[25]: @reddit-2024-05-07-question-about-defer-from-newbie-l2yf2tj
[26]: @steven-mccauley-2026-11-23-learning-jai-programming-episode-6 0:17:35
[27]: @jblow-2017-01-29-livestream-hotloaded-variable-tweak-file 1:14:49
[28]: @reddit-2024-03-04-questions-directives-ktcx9i8
[29]: @jblow-stream-2023-02-20-golden-monkeyfest-22 1:46:34
[30]: @jblow-stream-2023-10-11-gang-gang-ice-cream-so-good 2:11:47
[31]: @tsoding-daily-2026-07-10-making-adaptable-music-player 1:17:08
[32]: @jblow-stream-2021-05-24-editing-text-files 0:07:39
[33]: @corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel
[34]: @corpus-commits-2026-12-04-update-jai-compiler-version-kevinw-jai
[35]: @corpus-commits-2026-12-04-update-jai-syntax-highlighting-version-version-focus-editor
[36]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 2:27:34
[37]: @jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen 2:20:43
[38]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 4:18:38
[39]: @jblow-stream-2021-12-16-saturday-night-value-delivery-party 1:15:01
[40]: @jblow-stream-2021-12-19-delivering-value-people-short-stream 0:57:19
[41]: @jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae 2:49:10
[42]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings-d3gieebkau 0:38:13
[43]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings-d3gieebkau 0:52:01
