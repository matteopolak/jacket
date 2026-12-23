# Return values

Return values, multiple returns, named returns and `#must`.

## Return types

A procedure that returns values states their types in its signature, after `->`. A return type may be a polymorphic type bound by a parameter, as in `(x: $T) -> T`. A procedure whose result is a type can supply the type of a variable only if it is evaluated at compile time.[1][2][3][4]

A variable that receives a return value takes the type of that value. A struct may be a return type, and a struct returned by value is copied shallowly. A procedure may return an array whose length is fixed at compile time.[5][6][7][8]

## Multiple return values

A procedure can return several values. Its return list can be a parenthesized list of types, as in `-> (int, int)`, or a comma-separated list without parentheses, and each value has its own type. The example below shows the comma-separated form with an `int` and a `bool`.[9][10][11][12][13]

```jai
some_func :: () -> int, bool { ... }
```

A call can assign its returned values to several variables in one declaration, with each value going to its own variable, not packed into a tuple. The example below declares three variables from one call.[14][15][16]

```jai
screen_center, room_x0, room_x1 := get_camera_target_position_for_single_subroom(manager, hero_position);
```

A caller may ignore some returned values and is not required to unpack every one. A caller can examine only as many values as it needs, and it can use only the first return value.[17][18][19]

A call that returns several values can be an argument of another call, and it supplies only its first value, as a single argument. The other values are not spread over the parameters that follow, so a call that is the whole argument list is an error when the callee has a second parameter without a default. Passing several returned values through successive procedures is not supported, and a struct can carry them instead. In the example below, `f` takes two parameters, so the call is an error.[19][20][21][22]

```jai
f(one_two());
```

## Named return values

The return list may name each returned value, and the body assigns those values by name. Return values can also be declared without names. A named return value may have a default value, and a `return` may omit a value that has one. Array literals and types may appear in default values. The example below gives two of its three named return values a default of `0`.[23][24][25][26][27][28]

```jai
get_screen_index :: (manager: *Entity_Manager, position: Vector3) -> (screen_index: s32, screen_1: s32 = 0, screen_j: s32 = 0)
```

A name in a return list can be assigned in the body, and `return` can also pick a slot by name, as in `return (success = true, value = 3)`. A value without a name fills the result at its position among those values, named or not, as in `return 1, b = 2`. Writing a result twice is an error. A name that the return list does not have is an error. A named return value that the body does not assign keeps its starting value when the procedure returns early. A `return` that writes no value for a result without a name is an error, also when it picks the other results by name. A named return value of pointer type starts as `null`.[29][30]

## Return statements

A `return` with no expression ends the enclosing procedure. A procedure with a single return value may use `return` to hand back that value directly. A procedure with several return values accepts a bare `return` when each of them is named.[31][32][33][34]

Parentheses around a return list are optional, but a procedure type with several return values needs them when it is used as a parameter type. To let a caller change a value through a result, return a pointer to it.[35][36]

## Returns in macros

Within an `#expand` macro, `return,invoker` exits the procedure in which the macro was called. It may be the body of a one-line `if`, and return values follow the modifier, as in `return,invoker false;`.[37][38][39][40]

## #must

`#must` marks a return value that the caller has to use. A call to such a procedure that discards the value is a compile error.[41][42][43]

### Declaration

In a procedure declaration, `#must` is written after the return list. The example below shows a procedure with a named return value marked `#must`.[44]

```jai
platform_init :: (window: HWND) -> success: bool #must {
```

### Argument passing

A procedure declared with `#must` can be passed as an argument for a compile-time constant parameter of function type. The example below passes `add3`, which is declared with `#must`, to `foo`.[45]

```jai
foo :: ($f : (u32)->u32, a : u32) -> u32 { return f(f(a)); }
add3 :: (a : u32) -> u32 #must { return a + 3; }
foo(add3, 0)
```

### Checking

Enforcement of `#must` takes place during code generation rather than during type checking. Source that breaks the rule temporarily, such as during macro argument passing, is accepted, while generated code that breaks it is an error. The compiler also checks `#must` on the return values of macro expansions. A `#must` call whose value is used by `#ifx` is accepted.[46][47]

## Return errors

Omitting a required return value from a `return` statement is an error, and so is giving a value in a procedure with no return values. Declaring or assigning more names than the call returns is also an error. When a procedure declared to return `s32` returns a float value, the compiler reports a type mismatch.[48][49][50][51][52][53]

Return paths are checked recursively, with every branch of each `if` statement examined. The compiler warns when any branch fails to return, and it also warns about statements that follow a return in the same block.[54][55][56]

[1]: @reddit-2024-07-05-does-jai-support-return-type-inference-lbqw915
[2]: @jblow-stream-2020-12-04-programming-oceananigans-8 1:15:54
[3]: @jblow-stream-2021-07-04-aggro-situation 1:20:53
[4]: @jblow-stream-2021-03-22-compiler-fixnado 3:04:38
[5]: @unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics 0:37:37
[6]: @judah-2024-07-03-random-compile-time-bindings-generator-jai 0:46:51
[7]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7
[8]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1 2:28:01
[9]: @reddit-2022-05-23-some-questions-about-jai-i9os9wj
[10]: @reddit-2020-08-26-nonnull-pointers-g2wkok6
[11]: @jblow-stream-2025-03-05-finishing-reading-this-long-article-then 0:50:13
[12]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:15:17
[13]: @jblow-2015-03-10-arguments-return-values 0:28:33
[14]: @jblow-stream-2025-11-27-fast-travel 0:04:57
[15]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 0:28:11
[16]: @jblow-2015-03-10-arguments-return-values 0:34:30
[17]: @tsoding-daily-2026-09-28-implemented-subtitles 0:48:24
[18]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 0:27:56
[19]: @reddit-2023-02-10-transcript-december-2022-qa-j7ybd7v
[20]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 0:31:30
[21]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 0:32:20
[22]: @lucasmeijer/once-campfire-jai tests/richtext_corpus_test.jai:476
[23]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 0:03:17
[24]: @jblow-stream-2023-09-07-late-night-tired-sokoban-error-log 0:50:40
[25]: @jblow-stream-2025-04-19-ball-passing-oepzid4shum 1:09:34
[26]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line 1:46:23
[27]: @jblow-stream-cutting-down-trees 1:28:58
[28]: @jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems 0:32:32
[29]: @jblow-2015-03-10-arguments-return-values 0:53:51
[30]: @jblow-2015-03-10-arguments-return-values 0:52:27
[31]: @jblow-stream-2025-03-29-buying-melania-coin 1:24:48
[32]: @jblow-2015-03-10-arguments-return-values 0:56:14
[33]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 0:08:05
[34]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 0:13:30
[35]: @jblow-2015-03-10-arguments-return-values 0:29:04
[36]: @jblow-stream-2020-12-04-more-kompilerkleanup 0:33:15
[37]: @corpus-commits-2026-12-04-fixes-jai-version-kevinw-sgpu
[38]: @corpus-commits-2026-12-04-update-jai-syntax-highlighting-version-version-focus-editor
[39]: @corpus-commits-2026-12-03-updates-version-rluba-hyperserve
[40]: @corpus-commits-2026-12-04-3-remove-extra-dot-syntax-dbechrd-jai
[41]: @jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe 0:17:02
[42]: @unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics 0:41:04
[43]: @jblow-2015-03-10-arguments-return-values 1:00:38
[44]: @valigo-2025-01-19-jai-game-tools-programming-windows-taskbar 4:42:00
[45]: @reddit-2022-08-20-some-new-questions-about-jai-il2z0dj
[46]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg 0:57:29
[47]: @jblow-stream-delivering-value-people 2:05:04
[48]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 4:10:02
[49]: @jblow-stream-2022-07-18-line-must-be-drawn-here 0:16:28
[50]: @jblow-stream-2022-03-13-ui-situation 3:20:37
[51]: @jblow-stream-2021-07-04-aggro-situation 1:28:26
[52]: @jblow-stream-2025-03-19-overtime-contingency-protocol 1:08:58
[53]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 3:42:15
[54]: @jblow-stream-2025-07-14-compiler-game-programming 1:45:00
[55]: @jblow-stream-2021-05-04-editing-text-files-3 2:00:32
[56]: @jblow-stream-2020-12-04-compiler-lets-do-math-functions-then 4:33:44
