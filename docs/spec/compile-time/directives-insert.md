# #insert

`#insert` places code into the program at the point where it appears, and that code is often text written as a here string.

## Here strings

A here string runs from the point after `#string` through the matching terminator word, and it includes all the text in between. No semicolon is needed after a here string.[1][2]

```jai
text := #string DONE
Some text.
DONE
```

## `#insert`

### Operands

The `#insert` directive places a code value at the point where it appears, and that value may come from compile-time execution or be code represented as data. A string operand is read as code, and its syntax must be valid before it is inserted. A syntax tree is also accepted as an operand.[3][4][5][6][7]

The string can be built at compile time, for instance by a `#run` expression that fills a format string.[8][9]

### Names a metaprogram adds later

An `#insert` whose operand names something not declared yet waits while compilation can still make progress; the undeclared identifier is reported when it cannot. A metaprogram can therefore add the name late: one that calls `add_build_string` on the `TYPECHECKED_ALL_WE_CAN` phase message satisfies an `#insert tag_code;`, and a [`#placeholder`](messages.md#placeholder) declaration announces such a name.[10][11][12]

### Placement

The directive works in data scopes and in a cast such as `x.(#insert y)`, where it supplies the type. Inside a struct body it generates struct members.[13][14][15][16][17]

### Anonymous procedure forms

When `#insert` is followed by `-> string` and a body, it stands for a shorthand that defines and calls a procedure at compile time, and that procedure yields a string. With `-> Code` and a body, `#insert` returns the code that `#code` produces in that body.[18]

```jai
#insert -> string { ... }
```

```jai
#insert -> Code { return #code  ...   }
```

### Type checking

Code passed to `#insert` is type checked at the point of insertion. Code that `#insert` copies arrives without the inferred types it had.[19][20]

### Scope

Code inserted by `#insert` takes its scoping from the scope of the directive itself, and strings inserted this way receive the same scoping. An insertion builds a subscope, which connects outward to the enclosing scope.[21][22][23]

The form `#insert,scope(target)` takes, as a `Code` or `Scope` value, the scope in which the inserted code resolves. A macro that receives the call site as a `Code` value, for instance from `#caller_code`, can pass it to insert into the call site's scope.[24][25][26]

### Loop controls

Inside a `for` expansion, the directive takes named arguments called `break`, `continue` and `remove`, and each replaces that loop control in the inserted code, as [for expansions](../statements/for-expansion.md) describes. The replacement for `remove` can be `#assert false`.[27][28][29][30][31]

### Macros

A macro can use `#insert` to place its `code` parameter into the macro body. Code inserted from outside a macro has no access to the macro's internal variables.[32][33][34]

```jai
dest[di] = cast,trunc(u8) (#insert code);
```

To give the inserted code access to the macro's internal variables, among them `index`, write `#insert,scope()`. The code is then inserted in the macro's own scope rather than the caller's.[35][36][37]

```jai
macro :: (code: Code) #expand {
    index := 0;
    #insert,scope() code;
}
```

### Errors

Inserting a non-constant value is rejected. An `#insert` at file scope that inserts a statement, such as an assignment, is an error, because only declarations belong there. The compiler reports an error when there are too many recursive `#insert` directives.[38][39][40]

[1]: @jblow-2016-03-04-demo-code-modification 0:25:35
[2]: @jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe 1:04:11
[3]: @valigo-2026-05-19-world-not-ready-jai 0:08:48
[4]: @valigo-2026-05-19-world-not-ready-jai 0:15:24
[5]: @orphen-2026-01-15-game-zero-metaprogramming-part-ecs 0:00:36
[6]: @valigo-2026-05-19-world-not-ready-jai 0:09:48
[7]: @jblow-stream-delivering-value-people 1:06:28
[8]: @jblow-stream-2025-03-29-buying-melania-coin 1:15:35
[9]: @valigo-2025-10-15-test-runner-from-scratch-advanced 1:10:24
[10]: @jblow-2015-05-08-replacing-printf-part-3 0:02:24
[11]: @onelivesleft/jai-cookbook compiling/generate_code_for_tags.jai:59
[12]: @raphael-luba-2026-05-14-jai-compiler-bug-smashing-party 1:08:45
[13]: @jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai 3:39:08
[14]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 1:17:14
[15]: @judah-2023-04-14-jai-w-judah-001-insert-run 0:22:45
[16]: @valigo-2025-02-27-opengl-loader-library-jai-from-scratch 2:27:21
[17]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:36:27
[18]: @reddit-2022-11-15-question-about-insert-string-iwfr1xo
[19]: @valigo-2026-05-19-world-not-ready-jai 0:09:03
[20]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 0:10:04
[21]: @jblow-stream-2021-03-21-lets-essaying-prepare-expand-more-private 0:21:30
[22]: @jblow-stream-2020-12-04-compiler-attacc-bacc-end-3 4:09:11
[23]: @jblow-stream-2021-10-22-compiler-i-hardly 1:31:39
[24]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 1:01:31
[25]: @wookash-podcast-2026-04-22-valigos-cursed-jai-macros 0:24:04
[26]: @corpus-commits-2026-12-04-use-jai-version-iterator-scopes-order-rezich-enumerated
[27]: @jblow-stream-2023-02-18-compiler-q-people 1:41:21
[28]: @jblow-2022-12-21-programming-language-q-december-2022 1:33:23
[29]: @jblow-stream-2019-10-01-csi-compiler-source-improvement 3:10:40
[30]: @jblow-stream-2019-09-04-compiler-pro-gramming 3:58:07
[31]: @jblow-stream-2022-07-31-value-go-brrrrrrr 1:21:20
[32]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:52:10
[33]: @jblow-stream-2019-09-04-compiler-pro-gramming 1:06:59
[34]: @jblow-stream-rescuing-sidney-coleman-from-purgatory-3 0:23:00
[35]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:56:26
[36]: @jblow-2019-08-18-compiler-demo-macros-iteration 0:37:05
[37]: @jblow-stream-2025-04-27-late-night-visibility-stuff 0:50:52
[38]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:36:15
[39]: @jblow-stream-2020-12-04-programming-compiler-improvementing 1:39:58
[40]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:57:33
