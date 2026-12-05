# Control flow

`if`, `ifx`, `switch`, `while`, `goto`, `break`, `continue` and `assert`.

## `if` statements

### Forms

There are two forms of `if`: a runtime form and a compile-time form. [@software-unscripted-2025-11-15-jonathan-blow-programming-language-design, 0:19:50]

An `if` condition does not need parentheses. [@jblow-stream-2021-08-26-juicing-2, 3:39:12]

An `if` body may be a single statement without braces, or a single statement introduced by `then`. [@jblow-stream-2023-09-07-late-night-tired-sokoban-error-log, 0:50:45] [@reddit-2026-07-10-another-jai-ls-formatter-syntaxhighlight-owsutbo]

```jai
if x then y;
```

Stacked `if` conditions are permitted, and only the first one is checked. [@tsoding-daily-2022-12-10-coding-rope-secret-language-you-have, 1:08:44] [@tsoding-daily-2022-12-10-coding-rope-secret-language-you-have, 1:08:40]

The `if case` form matches integers, strings, enums, booleans, arrays and floats. [@steven-mccauley-2026-11-25-learning-jai-programming-episode-8, 0:17:03]

### Conditions and scope

Implicit conversion to `bool` applies only in an `if` condition, where arrays also convert implicitly. [@jblow-stream-2019-01-29-compiler-demo, 0:18:45] [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:07:45]

An `if` condition cannot contain a declaration. [@reddit-2023-02-10-transcript-december-2022-qa-j7ycska]

An `if` statement introduces no scope of its own. [@jblow-stream-2021-11-30-documentapalooza-day-2, 3:12:25]

### Errors

An `if` that has neither a `then` body nor an `else` body is rejected by the parser, and a trailing semicolon does not change that. [@jblow-stream-2021-03-22-rescuing-sidney-coleman-from-purgatory-3, 4:14:41]

## `ifx` expressions

### Form

The expression form of the conditional is `ifx`, whose branches are introduced by `then` and `else`. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:11:07]

The result of an `ifx` need not be stored in a variable. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:13:04]

The `then` and `else` operands must agree in type, and implicit casts are applied where needed. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:11:25]

Each `then` or `else` branch may be a block of several statements, and the last statement in that block supplies the branch's value. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:13:37] [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 1:30:39]

### Selection

The condition selects which operand supplies the value, and a false condition makes the `else` operand the result. [@jblow-stream-2023-02-03-chai-lattes-all-day-ehbtd82ak, 1:27:54] [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:07:20]

```jai
dt_scale := ifx buffered > 0 then gameplay_settings.buffered_1_top_speed else 1;
```

### Omitted branches

An `ifx` may have a `then` branch and no `else`. [@jblow-stream-2021-11-21-changing-laws-universe, 3:43:48]

```jai
value := ifx do_it then 24;
```

Without `else`, a false condition gives the default for the `then` expression's type. [@jblow-stream-2021-11-21-changing-laws-universe, 3:47:17] [@jblow-stream-2021-11-21-changing-laws-universe, 3:44:00]

When `then` is omitted and `else` is present, the condition's value serves as the result of the `then` branch. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:15:19]

## `switch` statements

### Cases

Each case begins with the keyword `case` followed by the value it matches. [@tsoding-daily-2022-12-10-coding-rope-secret-language-you-have, 1:05:50]

Each case value must be known at compile time. [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 3:07:15]

A case body contains statements until the next case label, or until the enclosing block closes. [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 0:58:34]

Even a `switch` with no cases has its condition compiled. [@jblow-stream-2026-02-05-value, 1:19:29]

### Fall-through

Execution does not pass to the next case by default; the `through` directive allows fall-through. [@valigo-2026-06-16-power-simplicity-jai, 0:14:46]

### Scopes

A `case x` clause opens a scope without braces. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:30:56]

Destructors and deferred statements run when a case scope ends. [@jblow-2017-05-27-demo-switch-location, 0:15:44]

### Completeness

Each conditional marked `complete` must address every member of its enum, and omitting one is a compile error. [@jblow-stream-2020-12-04-lets-debug-gameplay-maybe-more-profile, 2:43:00]

## `while` loops

### Condition declarations

A variable declared in a `while` condition can name the loop targeted by `break` or `continue`. [@reddit-2023-02-10-transcript-december-2022-qa-j7ycx8x] [@jblow-stream-2022-08-03-counter-strike-watch-party, 0:06:50]

```jai
while x := f(5) {
    break x;
}
```

In `while y := f(x)`, the loop keeps running while the declared value is produced, and that value may be an integer instead of a `bool`. [@jblow-stream-2022-08-03-counter-strike-watch-party, 1:17:04]

## `break` and `continue`

### `break`

A `break` is valid only inside a loop. [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 3:03:13]

An unlabeled `break` exits the innermost enclosing loop. [@jblow-stream-2019-09-04-compiler-pro-gramming, 5:06:59]

Naming a loop after `break` selects which loop is exited, and that loop may be an outer one. [@jblow-stream-2019-09-04-compiler-pro-gramming, 5:06:22] [@steven-mccauley-2026-11-25-learning-jai-programming-episode-9, 0:09:03]

`break x` exits the outer loop, whose iterator is `x`. [@reddit-2026-05-06-why-jai-wont-have-goto-okc0vbv]

```jai
for x: xs_array {

  for y: ys_array {

    break x; //breaks from top array
  }
}
```

### `continue`

`continue` skips the rest of the current iteration and proceeds to the next one. [@jblow-stream-2026-06-25-delivering-value-people, 1:16:15]

A `continue` may take a label and then applies to the enclosing loop with that label. [@jblow-stream-2026-06-25-delivering-value-people, 1:16:17]

### Labels

A loop control statement looks up its label starting in the scope that encloses the statement. [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 4:08:13]

Loop control that names a non-iterator identifier is reported as an error by the compiler. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages, 3:44:02]

## `goto`

The language has no `goto`. [@steven-mccauley-2026-11-25-learning-jai-programming-episode-8, 0:02:04]

## `assert`

### Runtime assertions

The argument of `assert` must be of type `bool`, so `assert 0` is not accepted. [@jblow-2015-04-20-hammering-font-code-1-2, 1:33:49]

`assert` is a run directive, and its result is checked when the directive returns. [@jblow-stream-2019-01-29-compiler-work, 1:45:12]

A failed `assert` may stop execution, and the report names the source location and lists the call stack. [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:09:37]

An assertion whose operand is an array or struct with zero fields crashes. [@tsoding-daily-2023-08-08-wait-but-whos-debugging-debugger, 0:50:48]

An assertion requiring a numeric `max duration` member fails on a null value. [@raphael-luba-2026-05-14-artisan-hand-crafts-js-html-slop, 2:59:13]

Supplying `ENABLE_ASSERT-false` to `Basic` redefines `assert()` as an empty macro. [@jblow-stream-2021-07-02-making-thing, 1:00:26]

### Compile-time assertions

Inside a routine, a compile-time assertion may test a struct's properties. [@jblow-stream-2021-12-24-late-night-chill-compiler-stream, 1:38:18]

The compiler treats a failed compile-time assertion as an error, and it reports the failure. [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 2:40:45] [@jblow-stream-2021-03-26-animation-export-plugin, 5:19:46]
