# defer

The `defer` statement and when deferred code runs.

## Syntax

Any kind of statement may be the operand of `defer`, including a declaration, a procedure call, an assignment or a compound assignment. [@jblow-stream-2019-01-29-big-structural-change-again-compiler-uh, 0:43:31] [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 4:38:44] [@jblow-stream-2022-07-06-bananas-resurrections, 0:31:14]

The operand may be an expression. [@jblow-stream-2021-03-22-rescuing-sidney-coleman-from-purgatory-3, 1:05:11]

```jai
defer 1 + 8;
```

The operand may be a block in braces. [@jblow-2016-03-04-demo-code-modification, 0:28:17]

```jai
defer { ... }
```

A group of statements may be enclosed in parentheses after `defer`. [@jblow-stream-2022-03-16-packaging-situation-plus-tea, 0:53:09]

```jai
defer (deinit(data); free(data);)
```

A `defer if` runs its statement only when the condition holds. [@jblow-stream-2023-12-18-game-n-compiler, 0:20:14]

```jai
defer if do_reset reset(builder);
```

## Scope and timing

A deferred statement runs when the scope containing its `defer` ends, and stays pending until then. [@valigo-2026-05-19-world-not-ready-jai, 0:23:38] [@jblow-stream-2026-05-25-compilerrrrrrr, 1:11:06]

A `defer` applies to any scope, not only to procedure bodies, including a block that is not placed inside a procedure. [@valigo-2026-05-19-world-not-ready-jai, 0:23:48] [@reddit-2026-05-07-why-jai-wont-have-goto-okew7pz]

A deferred statement in the outermost scope of a procedure runs when the procedure exits. [@jblow-stream-2019-09-04-compiler-cleanups-restructurings-d3gieebkau, 0:36:54]

A deferred statement in a nested block runs before that block closes. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:33:10]

A `return` that closes a scope also triggers the deferred statements of that scope. [@raphael-luba-2026-05-14-compiler-bug-smashing-party-lq89ewxwmvk, 0:42:13]

## Order

Several deferred statements in one scope run in reverse declaration order, so the last one declared runs first. [@steven-mccauley-2026-11-23-learning-jai-programming-episode-6, 0:08:31]

Deferred statements in an inner scope run before those in enclosing scopes. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:15:09]

## Evaluation

A deferred statement reads its variables when it runs, not when it is declared; scheduling a `defer` takes no snapshot of their contents. [@steven-mccauley-2026-11-23-learning-jai-programming-episode-6, 0:17:35] [@jblow-2017-01-29-livestream-hotloaded-variable-tweak-file, 1:14:49]

The expression of a `defer` is evaluated at runtime. [@reddit-2024-03-04-questions-directives-ktcx9i8]

The condition of `defer if` is evaluated when the deferred statement runs. [@jblow-stream-2020-12-04-programming-oceananigans-8, 1:07:03]

A `defer` adds no runtime overhead. [@jblow-stream-2023-10-11-gang-gang-ice-cream-so-good, 2:11:47]

## Loops and exits

A `defer` inside a loop body runs once per iteration of that body and does not wait for the enclosing function to end. [@jblow-stream-2019-09-04-compiler-cleanups-restructurings-d3gieebkau, 0:37:19] [@steven-mccauley-2026-11-23-learning-jai-programming-episode-6, 0:09:08]

A `defer` placed at the start of a loop body still runs when `break` or `continue` leaves that body. [@steven-mccauley-2026-11-25-learning-jai-programming-episode-9, 0:08:00]

When control leaves a block, only the deferred statements placed before the exit point run. [@jblow-stream-2019-11-06-chillaxed-compiler-working-stream, 0:53:37]

## Macros

A `defer` written in a macro runs no later than the end of the macro's own scope. [@jblow-stream-2021-05-24-editing-text-files, 0:07:39]

Within a macro body, `defer` is accepted only as one of the macro's outermost statements. [@jblow-stream-2021-12-19-delivering-value-people-short-stream, 0:57:19]

## Scope modifier

The `defer` keyword accepts a `scope` modifier, written `defer,scope(...)`. [@corpus-commits-2026-12-04-update-jai-syntax-highlighting-version-version-focus-editor]

The form `defer,scope(S)` places the deferred statement into the `Scope` value `S`, not into the macro's own scope. [@corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel]

For a macro that defers work into its caller, `defer,scope(S)` takes the place of a backticked `defer`. [@corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel]

The statement given to `defer,scope` may be a block. [@corpus-commits-2026-12-04-update-jai-compiler-version-kevinw-jai]

## Context stack

The form `push_context, defer_pop` pushes a context for the operation that follows it, and the earlier context returns when the enclosing function finishes. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 2:27:34]

The following line uses this form. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 2:27:34]

```jai
push_context, defer_pop .{value = 333};
```

The form `push_context,defer_pop(caller) expr;` pops the context when the scope `caller` ends. [@corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel]

In a macro, this form takes the place of the backticked `push_context,defer_pop expr;`. [@corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel]

## Static if

A `defer` nested in a `static if` branch is not attached to that branch's scope; it is placed in the enclosing function and runs when that function ends. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 4:18:38] [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:20:43]

## Exits and errors

A `return` in the body of a `defer` block is illegal, including the form `defer return`, and the compiler reports an error for such a `return`. [@jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae, 2:49:10] [@jblow-stream-2019-09-04-compiler-cleanups-restructurings-d3gieebkau, 0:52:01] [@jblow-stream-2019-09-04-compiler-cleanups-restructurings-d3gieebkau, 0:38:13]

A deferred statement may assign to a global variable ahead of an `or_return` that exits the function. [@valigo-2025-01-17-releasing-else-return-macros-today, 2:51:30]

```jai
defer global = 420
or_return sad
```

If the process receives SIGPIPE, deferred code does not run. [@tsoding-daily-2024-11-01-stress-testing-websocket-implementation, 1:22:36]
