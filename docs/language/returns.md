# Return values

Return values, multiple returns, named returns and `#must`.

## Return types

A function must state its return type or types in its signature, after `->`. A return type can be given as a compile-time value marked by a leading `$`, as in `-> $32`. A procedure whose result is a type can serve as the type of a variable only if it is evaluated at compile time or is polymorphic, which makes the type known during compilation. [@reddit-2024-07-05-does-jai-support-return-type-inference-lbqw915] [@jblow-stream-2020-12-04-programming-oceananigans-8, 1:15:54] [@jblow-stream-2021-07-04-aggro-situation, 1:20:53] [@jblow-stream-2021-03-22-compiler-fixnado, 3:04:38]

A variable that receives a return value takes the type of that value. A struct may be a return type, and a struct returned by value is copied shallowly. A procedure may return an array whose length is fixed at compile time. A procedure declared with `-> float` returns a `float`. [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 0:37:37] [@judah-2024-07-03-random-compile-time-bindings-generator-jai, 0:46:51] [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7] [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 2:28:01] [@jblow-stream-2020-06-22-programming-player-turning-transaction-system-2, 1:39:48]

## Multiple return values

A procedure can return several values. Its return list can be a parenthesized list of types, as in `-> (int, int)`, or a comma-separated list of types without parentheses. Any number of values may be returned, each with its own type, although an extremely large count may make the compiler fail. The example below shows the comma-separated form with an `int` and a `bool`. [@reddit-2022-05-23-some-questions-about-jai-i9os9wj] [@reddit-2020-08-26-nonnull-pointers-g2wkok6] [@jblow-stream-2025-03-05-finishing-reading-this-long-article-then, 0:50:13] [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:15:17] [@jblow-2015-03-10-arguments-return-values, 0:28:33] [@jblow-stream-2019-09-04-building-flatpaks-cmake-ninja-graalvm-docker, 1:16:42]

```jai
some_func :: () -> int, bool { ... }
```

A call can assign its returned values to several variables in one declaration, with each value going to its own variable, not packed into a tuple. The example below declares three variables from one call. [@jblow-stream-2025-11-27-fast-travel, 0:04:57] [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 0:28:11] [@jblow-2015-03-10-arguments-return-values, 0:34:30]

```jai
screen_center, room_x0, room_x1 := get_camera_target_position_for_single_subroom(manager, hero_position);
```

A caller may ignore some returned values and is not required to unpack every one. A caller can examine only as many values as it needs, and it can use only the first return value. [@tsoding-daily-2026-09-28-implemented-subtitles, 0:48:24] [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 0:27:56] [@reddit-2023-02-10-transcript-december-2022-qa-j7ybd7v]

A call that returns several values can be an argument of another call, and it supplies only its first value, as a single argument. The other values are not spread over the parameters that follow, so a call that is the whole argument list is an error when the callee has a second parameter without a default, and relaying several returned values through successive functions is not supported. A struct can carry them across the functions instead. The example below gives such a call as the whole argument list of `f`, which takes two parameters. [@reddit-2023-02-10-transcript-december-2022-qa-j7ybd7v] [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 0:31:30] [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 0:32:20] [@lucasmeijer/once-campfire-jai, tests/richtext_corpus_test.jai:476]

```jai
f(one_two());
```

## Named return values

The return list may name each returned value, separated by commas, and the body assigns those values by name. Return values can also be declared without names. A named return value may have a default value, and a return value with a default may be omitted. Array literals and types may appear in default values in argument and return declarations. The example below gives two of its three named return values a default of `0`. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:03:17] [@jblow-stream-2023-09-07-late-night-tired-sokoban-error-log, 0:50:40] [@jblow-stream-2025-04-19-ball-passing-oepzid4shum, 1:09:34] [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 1:46:23] [@jblow-stream-cutting-down-trees, 1:28:58] [@jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems, 0:32:32]

```jai
get_screen_index :: (manager: *Entity_Manager, position: Vector3) -> (screen_index: s32, screen_1: s32 = 0, screen_j: s32 = 0)
```

A name in a return list can be assigned in the body, and `return` can also pick a slot by name, as in `return (success = true, value = 3)`. A name that the return list does not have is an error. A named return value that the body does not assign keeps its starting value when the procedure returns early. For a named return value of an entity type, that starting value is `null`. [@jblow-2015-03-10-arguments-return-values, 0:53:51] [@jblow-2015-03-10-arguments-return-values, 0:52:27]

## Return statements

A `return` with no expression ends the enclosing procedure. A procedure with a single return value may use `return` to hand back that value directly. A procedure with several return values accepts a bare `return` when each of them is named. [@jblow-stream-2025-03-29-buying-melania-coin, 1:24:48] [@jblow-2015-03-10-arguments-return-values, 0:56:14] [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:08:05] [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:13:30]

Parentheses around a return list are optional, but a procedure with several return values needs them to disambiguate when it is passed as an argument. Returning an l-value is done by returning a pointer to the value. [@jblow-2015-03-10-arguments-return-values, 0:29:04] [@jblow-stream-2020-12-04-more-kompilerkleanup, 0:33:15]

## Returns in macros

Within an `#expand` macro, `return,invoker` exits the procedure in which the macro was called. The modifier `invoker` is accepted on `return`, and the statement may serve as the body of a postfix `if`. A return value follows the modifier, as in `return,invoker false;`, and several values may follow it. [@corpus-commits-2026-12-04-fixes-jai-version-kevinw-sgpu] [@corpus-commits-2026-12-04-update-jai-syntax-highlighting-version-version-focus-editor] [@corpus-commits-2026-12-03-updates-version-rluba-hyperserve] [@corpus-commits-2026-12-04-3-remove-extra-dot-syntax-dbechrd-jai]

## #must

The `#must` directive sets a flag on a declaration, marking it as one that must be received. Applied to a procedure, it prevents callers from ignoring its return values: a call to that procedure that does not use them makes the compiler report the discarded values. [@jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe, 0:17:02] [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 0:41:04] [@jblow-2015-03-10-arguments-return-values, 1:00:38]

### Declaration

In a procedure declaration, `#must` is written after the return list. The example below shows a procedure with a named return value marked `#must`. [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 4:42:00]

```jai
platform_init :: (window: HWND) -> success: bool #must {
```

### Argument passing

A procedure declared with `#must` can be passed as an argument for a compile-time constant parameter of function type. The example below passes `add3`, which is declared with `#must`, to `foo`. [@reddit-2022-08-20-some-new-questions-about-jai-il2z0dj]

```jai
foo :: ($f : (u32)->u32, a : u32) -> u32 { return f(f(a)); }
add3 :: (a : u32) -> u32 #must { return a + 3; }
foo(add3, 0)
```

### Checking

Enforcement of `#must` takes place during code generation rather than during typechecking. Source that breaks the rule temporarily, such as during macro argument passing, is accepted, while generated output that breaks it is an error. The compiler also checks `#must` on the return values of macro expansions. A call to a `#must` procedure from inside `#ifx` does not produce an incorrect error. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 0:57:29] [@jblow-stream-delivering-value-people, 2:05:04]

## Return errors

Omitting a required return value from a return statement is an error, and a return statement that gives a value in a procedure with no return values is also an error. Requesting more values from a call than the procedure provides is reported as an error. When a procedure declared to return `s32` produces a `float` value, the compiler reports a number mismatch. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 4:10:02] [@jblow-stream-2022-07-18-line-must-be-drawn-here, 0:16:28] [@jblow-stream-2022-03-13-ui-situation, 3:20:37] [@jblow-stream-2021-07-04-aggro-situation, 1:28:26] [@jblow-stream-2025-03-19-overtime-contingency-protocol, 1:08:58]

Return paths are checked recursively, with every branch of each `if` statement examined. The compiler warns when any branch fails to return, and it also warns about statements that follow a return in the same block. [@jblow-stream-2025-07-14-compiler-game-programming, 1:45:00] [@jblow-stream-2021-05-04-editing-text-files-3, 2:00:32] [@jblow-stream-2020-12-04-compiler-lets-do-math-functions-then, 4:33:44]

A compound declaration that takes two values from a procedure is an error once that procedure is changed to return one value. The compiler does not reuse the single value for both declarations. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 3:42:15]
