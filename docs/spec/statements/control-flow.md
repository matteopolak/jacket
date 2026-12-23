# Control flow

`if`, `ifx`, `case`, `while`, `break`, `continue` and `assert`.

## if statements

An `if` condition does not need parentheses. A block may be empty, and the body of an `if` may be a single statement written without braces. An `if` that has neither a `then` body nor an `else` body is an error, so `if x;` is rejected and `{}` is the body that does nothing.[1][2][3][4]

Conditions may be stacked, as in `if a if b print("both");`, and each one is checked. The `then` keyword may introduce a single statement as the body of a condition.[5][6][7]

```jai
if x then y;
```

An `if` condition cannot contain a declaration. The braces of an `if` open a scope, so a name declared inside is gone after it. A value in a condition is converted to `bool`, so an array can be tested for being empty, but assigning an array to a `bool` variable is a type mismatch.[8][9][10][11][12]

A plain `if` is evaluated while the program runs, and `#if` is its compile-time form. The `if x == { case ... }` form matches integers, strings, enums, booleans and floating-point values. It rejects arrays and structs.[13][14][15]

## ifx

`if` is a statement and cannot be used as an expression: `x := if flag then 1 else 2;` is an error. `ifx` is the expression form, and it works like a ternary operator. Its clauses are introduced by `then` and `else`, and its value may be used directly, with no variable receiving it.[16][17][18]

An `ifx` may omit `then`, in which case the condition's value is the result of the `then` branch. So `ifx a else b` gives `a` when `a` is true and `b` otherwise. When an `ifx` has an `else`, only the selected branch is evaluated.[19][20][21]

```jai
group_fraction := cast(float) (new_fill_weight / ifx root_weight else 1);
```

Both branches of an `ifx` must agree in type, and implicit casts are inserted where required. A branch may be a block with several statements, and its final statement supplies the value.[22][23][24][25][26][27]

When several names receive an `ifx` whose branches are calls with several results, each name gets its own value and type, and a missing `else` gives every name its default value. Both branches have to give the same number of values.

```jai
quotient, remainder := ifx exact then divide(a, b) else divide(a + b - 1, b);
```

An `ifx` written as a statement whose block bodies end in statements, such as assignments, runs as an `if` and gives no value.[28]

The `else` part may be left out. When the condition is false, the `ifx` then gives the default value of the `then` branch's type.[29][30][31][32][33]

```jai
value := ifx do_it then 24;
```

## case

`if x == { ... }` compares `x` with the value of each `case`. Jai has no `switch` statement. A case body holds statements up to the next `case` or the closing brace, and it has its own scope with no braces required. A statement deferred in a case body runs when that body ends.[34][35][36]

A case does not continue into the next one. The `#through;` directive at the end of a case makes it fall through to the following case.[37]

Case values must be constants, so a case cannot use the value of a runtime variable. The value being tested is evaluated even when there are no cases. With `#complete`, as in `if #complete x == {`, the cases must cover every member of the enum, or the compiler reports an error.[38][39][40][41]

## while loops

A `while` condition may be a declaration, as in `while x := f(5)`. The loop continues while the declared value is true as a condition, so an integer result works as well as a boolean. The language has no do-while loop: `do { ... } while cond;` is an error.[42][43]

The declared name also names the loop, so `break x` and `continue x` leave or continue it.[44][45]

```jai
while x := f(5) {
    break x;
}
```

## break and continue

`break` and `continue` are valid only inside a loop. Without a label, `break` exits the innermost loop. A label, which is a loop variable or the name declared by `while`, selects an enclosing loop.[46][47][48][49][50][51]

```jai
for x: xs_array {
    for y: ys_array {
        break x;  // leaves the loop over xs_array
    }
}
```

`continue` skips what remains of the current iteration and advances to the next one. `continue` takes a loop label in the same way as `break`.[52][53]

## goto

Jai has no `goto` statement.[54][55][56][57]

## assert

`assert` is not a keyword. The `Basic` module declares it as a macro (`#expand`), so it takes an optional message and format arguments, and it records the caller's location.[58][59][60]

`assert` expects a `bool` argument. A pointer is not converted, so `assert(p)` is a type error and `assert(p != null)` is correct. When an assertion fails, execution halts, and the report gives the source position and a call stack.[61][62]

### Compile-time assertions

`#assert condition;` checks a condition during compilation, for example the size of a struct. It may appear inside a procedure body. When the condition is false, the compiler reports an error that the `#assert` failed.[63][64][65]

[1]: @jblow-stream-2021-08-26-juicing-2 3:39:12
[2]: @jblow-stream-2023-09-07-late-night-tired-sokoban-error-log 0:50:45
[3]: @jblow-stream-2021-03-21-lets-improve-compiler 0:16:19
[4]: @jblow-stream-rescuing-sidney-coleman-from-purgatory-3 4:14:41
[5]: @tsoding-daily-2022-12-10-coding-rope-secret-language-you-have 1:08:44
[6]: @tsoding-daily-2022-12-10-coding-rope-secret-language-you-have 1:08:40
[7]: @reddit-2026-07-10-another-jai-ls-formatter-syntaxhighlight-owsutbo
[8]: @reddit-2023-02-10-transcript-december-2022-qa-j7ycska
[9]: @jblow-2022-12-21-programming-language-q-december-2022 1:57:03
[10]: @jblow-stream-2021-11-30-documentapalooza-day-2 3:12:25
[11]: @jblow-stream-2019-01-29-compiler-demo 0:18:45
[12]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:07:45
[13]: @software-unscripted-2025-11-15-jonathan-blow-programming-language-design 0:19:50
[14]: @valigo-2025-10-25-native-desktop-programming-immediate-mode-ui 3:07:24
[15]: @steven-mccauley-2026-11-25-learning-jai-programming-episode-8 0:17:03
[16]: @tsoding-daily-2024-12-10-jai-ready-production 2:29:04
[17]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:11:07
[18]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:13:04
[19]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:15:19
[20]: @jblow-stream-2023-07-12-treemap-viewer-part-3 2:07:20
[21]: @jblow-stream-2021-11-21-changing-laws-universe 3:44:09
[22]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 1:30:39
[23]: @steven-mccauley-2026-11-25-learning-jai-programming-episode-8 0:10:06
[24]: @jblow-stream-2020-07-23-programming-ocean-antics 3:51:20
[25]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:11:25
[26]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:13:37
[27]: @jblow-stream-2023-02-03-chai-lattes-all-day 1:27:54
[28]: @mimhufford/adventofcode 2019/18.jai:14
[29]: @jblow-stream-2021-11-21-changing-laws-universe 3:18:57
[30]: @jblow-stream-2021-11-21-changing-laws-universe 3:19:02
[31]: @jblow-stream-2021-11-21-changing-laws-universe 3:43:48
[32]: @jblow-stream-2021-11-21-changing-laws-universe 3:47:17
[33]: @jblow-stream-2021-11-21-changing-laws-universe 3:44:00
[34]: @tsoding-daily-2022-12-10-coding-rope-secret-language-you-have 1:05:50
[35]: @unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics 0:58:34
[36]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 2:30:56
[37]: @valigo-2026-06-16-power-simplicity-jai 0:14:46
[38]: @valigo-2025-10-25-native-desktop-programming-immediate-mode-ui 3:07:15
[39]: @jblow-2017-05-27-q-switch-location 0:02:38
[40]: @jblow-stream-2026-02-05-value 1:19:29
[41]: @jblow-stream-2020-12-04-lets-debug-gameplay-maybe-more-profile 2:43:00
[42]: @jblow-stream-2022-08-03-counter-strike-watch-party 1:17:04
[43]: @tsoding-daily-2026-10-31-last-audio-library-youll-need 1:50:49
[44]: @reddit-2023-02-10-transcript-december-2022-qa-j7ycx8x
[45]: @jblow-stream-2022-08-03-counter-strike-watch-party 0:06:50
[46]: @jblow-stream-2020-01-07-metaprogramming-stuff-2 3:03:13
[47]: @jblow-stream-2019-09-04-compiler-pro-gramming 5:06:59
[48]: @jblow-stream-2019-09-04-compiler-pro-gramming 5:06:22
[49]: @steven-mccauley-2026-11-25-learning-jai-programming-episode-9 0:09:03
[50]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages 3:44:02
[51]: @reddit-2026-05-06-why-jai-wont-have-goto-okc0vbv
[52]: @jblow-stream-2026-06-25-delivering-value-people 1:16:15
[53]: @jblow-stream-2026-06-25-delivering-value-people 1:16:17
[54]: @steven-mccauley-2026-11-25-learning-jai-programming-episode-8 0:02:04
[55]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 2:01:13
[56]: @tsoding-daily-2025-01-02-what-do-you-need-select-poll 1:26:53
[57]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line 1:47:43
[58]: @jblow-stream-2019-01-29-compiler-work 1:45:12
[59]: @jblow-stream-2019-01-29-compiler-programming-6 0:54:53
[60]: @jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm 0:19:13
[61]: @jblow-stream-2022-03-18-undo-situation 1:16:10
[62]: @jblow-stream-2023-07-12-treemap-viewer-part-3 2:09:37
[63]: @jblow-stream-2021-12-24-late-night-chill-compiler-stream 1:38:18
[64]: @jblow-stream-2021-03-26-animation-export-plugin 5:19:46
[65]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 2:40:45
