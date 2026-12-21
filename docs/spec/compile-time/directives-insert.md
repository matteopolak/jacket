# #insert and body text

`#insert`, `#body_text` and here strings.

## Here strings

A here string runs from the point after `#string` through the matching terminator word, and it includes all the text in between. No semicolon is needed after a here string.[1][2]

```jai
#string DONE
```

## `#insert`

### Operands

The `#insert` directive places a code value at the point where it appears, and that value may come from compile-time execution or be code represented as data. A string operand is read as code, and its syntax must be valid before it is inserted. A syntax tree is also accepted as an operand.[3][4][5][6][7]

The directive can also take code produced by a `#run` expression, combined with a format string. Formatting placeholders are processed in a string that `#insert` assembles.[8][9]

### Names a metaprogram adds later

An `#insert` whose operand names something no source declares yet waits as long as a metaprogram can still add code. A metaprogram that adds the name with `add_build_string` after the `TYPECHECKED_ALL_WE_CAN` phase message satisfies it, as in `#insert tag_code;`. The unknown name is reported only once no more code can arrive.[10]

### Placement

The directive works in data scopes, and it is also valid inside a struct dereference, as in `x.(#insert y)`. Inside a struct body, it generates struct members, and it can turn code describing a struct into an actual struct. An expression can also be inserted into the body of `main`.[11][12][13][14][15]

### Anonymous procedure forms

When `#insert` is followed by `-> string` and a body, it stands for a shorthand that defines and calls a procedure at compile time, and that procedure yields a string. With `-> Code` and a body, `#insert` returns the code that `#code` produces in that body.[16]

```jai
#insert -> string { ... }
```

```jai
#insert -> Code { return #code  ...   }
```

### Type checking

Code passed to `#insert` is type checked at the point of insertion. Code that `#insert` copies arrives without the inferred types it had.[17][18]

### Scope

Code inserted by `#insert` takes its scoping from the scope of the directive itself, and strings inserted this way receive the same scoping. An insertion builds a subscope, which connects outward to the enclosing scope. Generated code is placed in the scope it originates from.[19][20][21][22]

The directive can take a `scope(caller_code)` argument together with a `Code` result type. The `insert scope` form puts metaprogram output at the call site's scope, and `#insert` can insert a scope whose declarations are visible to the current code.[23][24][25]

### Loop controls

Inside a `for` expansion, the directive takes named arguments called `break`, `continue`, and `remove`, and each one replaces the corresponding loop control. The `remove` keyword can take `#assert false` as its value. A `continue` in a `for` body can be redirected to a construct of choice, and this includes vector4-style loop expansions.[26][27][28][29][30]

```jai
#insert (break = {break bucket;}, remove = {bucket.occupied[i]=false; bucket.count-=1;}) body;
```

A statement that follows `break` in a block of an inserted macro body produces a compiler warning. By default, code given to `#insert` has no view of the surrounding loop variables.[31][32]

### Macros

A macro can use `#insert` to place its `code` parameter into the macro body. Code inserted from outside a macro has no access to the macro's internal variables.[33][34][35]

```jai
dest[di] = cast(trunc(u8) (#insert code));
```

`#insert_internal` gives the code it inserts access to the macro's internal variables, among them `index`. The directive puts the expanded value of `code` into the enclosing text, and this keeps the code in the macro's own scope rather than the caller's.[36][37][38][39]

```jai
macro :: (code: Code) #expand f
#insert_internal code;
```

### Errors

Inserting a non-constant value is rejected. An `#insert` at file scope that inserts a statement, such as an assignment, is an error, because only declarations belong there. The compiler reports an error when there are too many recursive `#insert` directives.[40][41][42]

## Body text

### Struct body text

Body text is code whose output forms the body of a struct, so the body is generated rather than written in place. The generated output is a string that becomes that body. A body text must yield a whole struct.[43][44]

### Procedure body text

Body text can produce a procedure that differs depending on the struct that uses it as a constructor. It can also introduce conditional behavior into a function body. Code produced in body text belongs to the scope of the function that the body text is attached to. A body text procedure that returns null rejects the type it is applied to.[45][46][47][48]

### `#body_text`

The `#body_text` directive takes a string of Jai source and compiles it as the body of a procedure, and a string produced by code can be compiled in the same way. A type generated with `#body_text` can be used with the `Soa` syntax. A procedure that uses `#body_text` can receive a warning. Return-value analysis runs on the empty body before the generated text is processed.[49][50][51][52]

```jai
#body_text {
return "return 0;";
```

[1]: @jblow-2016-03-04-demo-code-modification 0:25:35
[2]: @jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe 1:04:11
[3]: @valigo-2026-05-19-world-not-ready-jai 0:08:48
[4]: @valigo-2026-05-19-world-not-ready-jai 0:15:24
[5]: @orphen-2026-01-15-game-zero-metaprogramming-part-ecs 0:00:36
[6]: @valigo-2026-05-19-world-not-ready-jai 0:09:48
[7]: @jblow-stream-delivering-value-people 1:06:28
[8]: @jblow-stream-2025-03-29-buying-melania-coin 1:15:35
[9]: @valigo-2025-10-15-test-runner-from-scratch-advanced 1:10:24
[10]: @onelivesleft/jai-cookbook compiling/generate_code_for_tags.jai:59
[11]: @jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai 3:39:08
[12]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 1:17:14
[13]: @judah-2023-04-14-jai-w-judah-001-insert-run 0:22:45
[14]: @valigo-2025-02-27-opengl-loader-library-jai-from-scratch 2:27:21
[15]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:36:27
[16]: @reddit-2022-11-15-question-about-insert-string-iwfr1xo
[17]: @valigo-2026-05-19-world-not-ready-jai 0:09:03
[18]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 0:10:04
[19]: @jblow-stream-2021-03-21-lets-essaying-prepare-expand-more-private 0:21:30
[20]: @jblow-stream-2020-12-04-compiler-attacc-bacc-end-3 4:09:11
[21]: @jblow-stream-2021-10-22-compiler-i-hardly 1:31:39
[22]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:14:40
[23]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 1:01:31
[24]: @wookash-podcast-2026-04-22-valigos-cursed-jai-macros 0:24:04
[25]: @jblow-stream-2024-11-06-compiler-q-september-2024 1:20:52
[26]: @jblow-stream-2023-02-18-compiler-q-people 1:41:21
[27]: @jblow-2022-12-21-programming-language-q-december-2022 1:33:23
[28]: @jblow-stream-2019-10-01-csi-compiler-source-improvement 3:10:40
[29]: @jblow-stream-2019-09-04-compiler-pro-gramming 3:58:07
[30]: @jblow-stream-2022-07-31-value-go-brrrrrrr 1:21:20
[31]: @jblow-stream-2019-09-04-compiler-pro-gramming 4:56:42
[32]: @jblow-stream-2019-09-04-compiler-pro-gramming 5:02:31
[33]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:52:10
[34]: @jblow-stream-2019-09-04-compiler-pro-gramming 1:06:59
[35]: @jblow-stream-rescuing-sidney-coleman-from-purgatory-3 0:23:00
[36]: @jblow-stream-2019-09-04-compiler-pro-gramming 0:33:20
[37]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:56:26
[38]: @jblow-stream-2022-01-01-making-value-people 1:47:22
[39]: @jblow-2019-08-18-compiler-demo-macros-iteration 0:37:05
[40]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 2:36:15
[41]: @jblow-stream-2020-12-04-programming-compiler-improvementing 1:39:58
[42]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:57:33
[43]: @jblow-2019-11-02-implementing-user-level-soa-functionality-part 0:06:07
[44]: @jblow-2016-03-17-demo-structs-parameters 1:06:14
[45]: @jblow-stream-2019-01-29-compiler-debugging-maybe-optimization-1 2:09:37
[46]: @jblow-2016-03-17-demo-structs-parameters 1:05:44
[47]: @jblow-2015-04-02-polymorphic-procedures-part-2 0:44:16
[48]: @jblow-2015-04-02-q-polymorphic-procedures 0:30:06
[49]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 2:19:48
[50]: @jblow-2018-06-06-q-after-compiler-demo-small-features 0:14:36
[51]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 0:37:59
[52]: @reddit-2021-02-25-soa-memory-layout-still-focus-jai-gopd41b
