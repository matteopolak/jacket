# defer

The `defer` statement and when deferred code runs.

## Syntax

The `defer` keyword is followed by one statement, which does not run where it is written. Any statement can be deferred, including a declaration, and a block can serve as the deferred statement. A deferred block may contain a `for` loop.[1][2][3][4]

A deferred statement can be an expression, an assignment such as the one below, or a compound assignment such as `range *= 2`.[5][6][7]

```jai
defer doing_level_init = false;
```

A deferred statement can also be an `if` statement. The example below calls `reset` at the end of the scope when `do_reset` holds.[8][9]

```jai
defer if do_reset reset(builder);
```

## Scope and exit

The deferred statement runs when the current scope ends, and that scope may be a loop body or a block nested in a procedure body. `defer` works at block level, not only at procedure level.[10][11][12][13]

A deferred statement runs when its scope closes by any exit, including an early `return`. Leaving a block runs only those deferred statements that were reached before control left. The top-level scope of a function runs its deferred statements at function exit.[14][15][16]

### Early return

A deferred statement runs before the procedure returns, including a `return,invoker` made by a macro, so it may change a global variable first.[17]

### Loop bodies

Code deferred within a loop body is tied to that body's scope, so it executes once for every pass through the body and not at the end of the enclosing procedure. A `defer` at the start of a loop body makes a counter advance even when `continue` leaves the body early. The loop below prints `0, 1, 2, `, because each increment runs after the `print`.[18][19][20][21]

```jai
i := 0;
while i < 3 {
    defer i += 1;
    print("%, ", i);
}
```

## Execution order

Several deferred statements in the same scope run in the reverse of the order in which they were deferred, so the most recently deferred one runs first. Deferred statements of an inner scope run before those of the enclosing scope.[22][23][24][25]

## Evaluation

Variables referenced by a deferred statement are read when that statement executes: `defer` does not copy the value of a variable when it is scheduled. The compiler places the deferred code before each exit of the scope, so `defer` adds no run-time bookkeeping.[26][27][28][29][30]

## Macros

A plain `defer` inside a macro belongs to the scope in the macro where it is written, so it runs no later than the end of the macro. `defer,scope(S)` takes a `Scope` value `S` and places the deferred statement in that scope instead.[31][32][33][34][35]

The older form `` `defer `` places the statement in the scope of the macro call. It has to be a statement of the macro's own body: inside a nested block of the macro it is an error.[36]

## Context

`push_context,defer_pop c;` pushes the context `c` and pops it when the enclosing scope ends, which restores the previous context. `push_context,defer_pop(caller) c;` pops it when the `Scope` named `caller` closes. The example below pushes a copy of the current context.[37][33]

```jai
c := context;
push_context,defer_pop c;
```

## Static if

A `#if` branch does not open a scope, so a `defer` inside one belongs to the surrounding block and runs when that block ends.[38][39]

## Restrictions

`defer return;` is an error, and so is a `return` inside the body of a `defer`.[40][41][42]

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
[36]: @jblow-stream-2021-12-19-delivering-value-people-short-stream 0:57:19
[37]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 2:27:34
[38]: @jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen 2:20:43
[39]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 4:18:38
[40]: @jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae 2:49:10
[41]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings-d3gieebkau 0:38:13
[42]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings-d3gieebkau 0:52:01
