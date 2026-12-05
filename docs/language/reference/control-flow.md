# Control flow

`if`, `ifx`, `switch`, `while`, `goto`, `break`, `continue` and `assert`.

## `if` statements

### Form

An `if` condition does not need parentheses. The parser rejects an `if` that has neither a `then` block nor an `else` block, even when a semicolon follows it. The body of an `if` may be a single statement without braces. [@jblow-stream-2021-08-26-juicing-2, 3:39:12] [@jblow-stream-rescuing-sidney-coleman-from-purgatory-3, 4:14:41] [@jblow-stream-2023-09-07-late-night-tired-sokoban-error-log, 0:50:45] [@reddit-2026-07-10-another-jai-ls-formatter-syntaxhighlight-owsutbo]

```jai
if x then y;
```

### Conditions

Implicit conversion to `bool` happens only at an `if` condition, and no other position accepts it. An array converts implicitly to `bool` in that position. A declaration cannot appear inside an `if` condition. Conditions may be stacked syntactically, and only the first stacked condition is checked. [@jblow-stream-2019-01-29-compiler-demo, 0:18:45] [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:07:45] [@reddit-2023-02-10-transcript-december-2022-qa-j7ycska] [@tsoding-daily-2022-12-10-coding-rope-secret-language-you-have, 1:08:44] [@tsoding-daily-2022-12-10-coding-rope-secret-language-you-have, 1:08:40]

### Evaluation

An `if` condition can be evaluated at runtime, and the language has separate runtime and compile-time forms of `if` statements. An `if` introduces no scope of its own. [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 3:07:24] [@software-unscripted-2025-11-15-jonathan-blow-programming-language-design, 0:19:50] [@jblow-stream-2021-11-30-documentapalooza-day-2, 3:12:25]

## `if` expressions

An `if` may appear in expression position, and an `if` expression may leave out its `else` branch. Without `else`, it produces the default value for the type of the `then` expression. [@tsoding-daily-2024-12-10-jai-ready-production, 2:29:04] [@jblow-stream-2021-11-21-changing-laws-universe, 3:18:57] [@jblow-stream-2021-11-21-changing-laws-universe, 3:19:02]

Each branch of an `if` expression may hold several statements in a block. A branch's final statement has to produce a value. The types of the `then` and `else` expressions must agree. [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 1:30:39] [@steven-mccauley-2026-11-25-learning-jai-programming-episode-8, 0:10:06] [@jblow-stream-2020-07-23-programming-ocean-antics, 3:51:20]

## `ifx` expressions

### Form

The `ifx` form is an expression-level conditional with `then` and `else` clauses, and it behaves like a ternary operator. Its result can be used without being assigned to a variable. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:11:07] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:13:04]

### Branch values

The branch expressions are required to have matching types, and needed casts are inserted implicitly. In block form, each `then` or `else` block yields the value of its final statement. An `ifx` with an `else` clause selects the `else` value when its condition is false, and the `then` value when its condition is true. The selected branch's value becomes the result of the expression. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:11:25] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:13:37] [@jblow-stream-2023-02-03-chai-lattes-all-day-ehbtd82ak, 1:27:54] [@jblow-stream-2021-11-21-changing-laws-universe, 3:44:09] [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:07:20]

```jai
dt_scale := ifx buffered > 0 then gameplay_settings.buffered_1_top_speed else 1;
```

### Omitted clauses

Leaving out `then` while keeping `else` makes the value of the condition serve as the `then` result. Without `else`, a false condition yields the default value for the type of the `then` expression. [@jblow-stream-2021-11-21-changing-laws-universe, 3:47:17] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:15:19] [@jblow-stream-2021-11-21-changing-laws-universe, 3:43:48]

```jai
value := ifx do_it then 24;
```

## `switch`

### Cases

Each case starts with the keyword `case`, followed by the case value. Statements in a case body continue up to the next `case`, or up to the close of the enclosing block. A `case` forms its own scope without using braces. A case breaks by default, so control does not pass into the following case. The `through` directive makes control fall through into the next case. [@tsoding-daily-2022-12-10-coding-rope-secret-language-you-have, 1:05:50] [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 0:58:34] [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:30:56] [@valigo-2026-06-16-power-simplicity-jai, 0:14:46]

### Compile-time values

Case values must be known at compile time, so a case cannot use a runtime variable's value. Code for a switch's condition is emitted even when the switch has no cases. [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 3:07:15] [@jblow-2017-05-27-q-switch-location, 0:02:38] [@jblow-stream-2026-02-05-value, 1:19:29]

### Coverage and `if case`

A conditional that carries the `complete` tag must cover every member of its enum, and otherwise the compiler emits an error. An `if case` can branch on booleans, arrays, enums, strings and integers, as well as floating-point values. [@jblow-stream-2020-12-04-lets-debug-gameplay-maybe-more-profile, 2:43:00] [@steven-mccauley-2026-11-25-learning-jai-programming-episode-8, 0:17:03]

## `while`

### Declared conditions

A `while` condition may declare a variable. The loop continues while the initializer yields a value, and that value need not be boolean. A variable declared this way can be the iterator name that `break` targets. [@jblow-stream-2022-08-03-counter-strike-watch-party, 1:17:04] [@reddit-2023-02-10-transcript-december-2022-qa-j7ycx8x]

```jai
while x := f(5) {
    break x;
}
```

### Naming

A named `while` loop can be exited by `break` with that name. A variable declared in the condition can also be named by `continue`. The language has no do-while loop. [@steven-mccauley-2026-11-25-learning-jai-programming-episode-9, 0:09:03] [@jblow-stream-2022-08-03-counter-strike-watch-party, 0:06:50] [@tsoding-daily-2026-10-31-last-audio-library-youll-need, 1:50:49]

## `break` and `continue`

### Loop control targets

Loop control starts its search in the scope that encloses the loop control statement. Naming something other than an iterator variable as the target of loop control is reported as an error. [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 4:08:13] [@jblow-stream-2019-10-01-compiler-programming-better-error-messages, 3:44:02]

### `break`

A `break` must appear inside some loop. Without a label, `break` leaves the innermost loop that encloses it. A labeled `break` exits the loop it names, which can be an enclosing loop outside the innermost one. [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 3:03:13] [@jblow-stream-2019-09-04-compiler-pro-gramming, 5:06:59] [@jblow-stream-2019-09-04-compiler-pro-gramming, 5:06:22] [@reddit-2026-05-06-why-jai-wont-have-goto-okc0vbv]

```jai
for x: xs_array {

  for y: ys_array {

    break x; //breaks from top array
  }
}
```

### `continue`

A `continue` can name a loop label, which makes it apply to that enclosing loop. Executing `continue` skips the rest of the current iteration and moves to the next one. [@jblow-stream-2026-06-25-delivering-value-people, 1:16:15] [@jblow-stream-2021-07-24-soko-ban, 1:27:06] [@jblow-stream-2026-06-25-delivering-value-people, 1:16:17]

```jai
if other == t continue;
```

## `goto`

The language has no `goto` statement or construct. [@steven-mccauley-2026-11-25-learning-jai-programming-episode-8, 0:02:04] [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 2:01:13]

## `assert`

### Form

`assert` is a run directive, and its result is checked when the directive returns. Its argument is expected to be a `bool`. Passing a `*Entity` value to `assert` produces a mismatching-indirection error. [@jblow-stream-2019-01-29-compiler-work, 1:45:12] [@jblow-stream-2022-03-18-undo-situation, 1:16:10]

### Failures

When an `assert` fails, execution can stop, and the report includes the source location of the failure and the call stack. Inside a function, a compile-time assertion can check properties of a struct. When a compile-time assertion fails, the compiler treats the failure as an error. [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:09:37] [@jblow-stream-2021-12-24-late-night-chill-compiler-stream, 1:38:18] [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 2:40:45]
