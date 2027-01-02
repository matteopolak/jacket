# Return values

A procedure can return one value or several, which may be named and may be marked as required.

## Return types

A procedure that returns values states their types in its signature, after `->`. A return type may be a polymorphic type bound by a parameter, as in `(x: $T) -> T`. A procedure whose result is a type can supply the type of a variable only if it is evaluated at compile time.[1][2][3][4]

A variable that receives a return value takes the type of that value. A struct may be a return type, and a struct returned by value is copied shallowly. A procedure may also return an array whose length is fixed at compile time.[5][6][7][8]

## Multiple return values

A procedure can return several values, each with its own type. The return list can be parenthesized, as in `-> (int, int)`, or written with commas and no parentheses, as here with an `int` and a `bool`.[9][10][11][12][13]

```jai
some_func :: () -> int, bool { ... }
```

A call can assign its returned values to several variables in one declaration, and each value goes to its own variable rather than being packed into a tuple.[14][15][16]

```jai
screen_center, room_x0, room_x1 := get_camera_target_position_for_single_subroom(manager, hero_position);
```

A caller may ignore some returned values: it examines only as many as it needs, and it can use only the first.[17][18][19]

The name `_` takes a value that the program does not need. It always exists without being declared, one statement can use it several times, and it can also be the name in a declaration. Reading it is an error.[20]

```jai
a, _, _, d = some_function();
_, output := run_command(..args);
```

A call that returns several values can be an argument of another call, and it then supplies only its first value, as a single argument. The other values are not spread over the parameters that follow, so a call that is the whole argument list is an error when the callee has a second parameter without a default. Passing several returned values through successive procedures is not supported, and a struct can carry them instead. With an `f` that takes two parameters, this call is an error.[19][21][22][23]

```jai
f(one_two());
```

## Named return values

The return list may name each returned value, and the body assigns those values by name, though return values can also be declared without names. A named return value may have a default value, and a `return` may omit a value that has one. Array literals and types may appear in default values.[24][25][26][27][28][29]

```jai
get_screen_index :: (manager: *Entity_Manager, position: Vector3) -> (screen_index: s32, screen_1: s32 = 0, screen_j: s32 = 0)
```

A name in a return list can be assigned in the body, and `return` can also pick a slot by name, as in `return (success = true, value = 3)`. A value without a name fills the result at its position among those values, named or not, as in `return 1, b = 2`. Writing a result twice is an error, and so is a name that the return list does not have. A named return value that the body does not assign keeps its starting value when the procedure returns early. A `return` that writes no value for a result without a name is an error, also when it picks the other results by name. A named return value of pointer type starts as `null`.[30][31]

## Return statements

A `return` with no expression ends the enclosing procedure. A procedure with a single return value may use `return` to hand back that value directly, and a procedure with several accepts a bare `return` when each of them is named.[32][33][34][35]

Parentheses around a return list are optional, but a procedure type with several return values needs them when it is used as a parameter type. To let a caller change a value through a result, return a pointer to it.[36][37]

## Returns in macros

Within an `#expand` macro, `return,invoker` exits the procedure in which the macro was called. It may be the body of a one-line `if`, and return values follow the modifier, as in `return,invoker false;`.[38][39][40][41]

## #must

`#must` marks a return value that the caller has to use, and a call to such a procedure that discards the value is a compile error.[42][43][44]

### Declaration

In a procedure declaration, `#must` is written after the return list.[45]

```jai
platform_init :: (window: HWND) -> success: bool #must {
```

### Argument passing

A procedure declared with `#must` can be passed as an argument for a compile-time constant parameter of procedure type, as `add3` is passed to `foo` here.[46]

```jai
foo :: ($f : (u32)->u32, a : u32) -> u32 { return f(f(a)); }
add3 :: (a : u32) -> u32 #must { return a + 3; }
foo(add3, 0)
```

### Checking

`#must` is enforced on the code that is generated, not as the source is type checked: source that breaks the rule only temporarily, such as during macro argument passing, is accepted, while generated code that breaks it is an error. The compiler also checks `#must` on the return values of macro expansions. A `#must` call whose value is used by `#ifx` is accepted.[47][48]

## Return errors

Omitting a required return value from a `return` statement is an error, and so is giving a value in a procedure with no return values. Declaring or assigning more names than the call returns is also an error, and when a procedure declared to return `s32` returns a float value, the compiler reports a type mismatch.[49][50][51][52][53][54]

Return paths are checked recursively, with every branch of each `if` statement examined. The compiler warns when any branch fails to return, and it also warns about statements that follow a return in the same block.[55][56][57]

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
[20]: @jblow-stream-2023-08-21-compiler 2:30:33
[21]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 0:31:30
[22]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 0:32:20
[23]: @lucasmeijer/once-campfire-jai tests/richtext_corpus_test.jai:476
[24]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 0:03:17
[25]: @jblow-stream-2023-09-07-late-night-tired-sokoban-error-log 0:50:40
[26]: @jblow-stream-2025-04-19-ball-passing-oepzid4shum 1:09:34
[27]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line 1:46:23
[28]: @jblow-stream-cutting-down-trees 1:28:58
[29]: @jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems 0:32:32
[30]: @jblow-2015-03-10-arguments-return-values 0:53:51
[31]: @jblow-2015-03-10-arguments-return-values 0:52:27
[32]: @jblow-stream-2025-03-29-buying-melania-coin 1:24:48
[33]: @jblow-2015-03-10-arguments-return-values 0:56:14
[34]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 0:08:05
[35]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 0:13:30
[36]: @jblow-2015-03-10-arguments-return-values 0:29:04
[37]: @jblow-stream-2020-12-04-more-kompilerkleanup 0:33:15
[38]: @corpus-commits-2026-12-04-fixes-jai-version-kevinw-sgpu
[39]: @corpus-commits-2026-12-04-update-jai-syntax-highlighting-version-version-focus-editor
[40]: @corpus-commits-2026-12-03-updates-version-rluba-hyperserve
[41]: @corpus-commits-2026-12-04-3-remove-extra-dot-syntax-dbechrd-jai
[42]: @jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe 0:17:02
[43]: @unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics 0:41:04
[44]: @jblow-2015-03-10-arguments-return-values 1:00:38
[45]: @valigo-2025-01-19-jai-game-tools-programming-windows-taskbar 4:42:00
[46]: @reddit-2022-08-20-some-new-questions-about-jai-il2z0dj
[47]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg 0:57:29
[48]: @jblow-stream-delivering-value-people 2:05:04
[49]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 4:10:02
[50]: @jblow-stream-2022-07-18-line-must-be-drawn-here 0:16:28
[51]: @jblow-stream-2022-03-13-ui-situation 3:20:37
[52]: @jblow-stream-2021-07-04-aggro-situation 1:28:26
[53]: @jblow-stream-2025-03-19-overtime-contingency-protocol 1:08:58
[54]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 3:42:15
[55]: @jblow-stream-2025-07-14-compiler-game-programming 1:45:00
[56]: @jblow-stream-2021-05-04-editing-text-files-3 2:00:32
[57]: @jblow-stream-2020-12-04-compiler-lets-do-math-functions-then 4:33:44
