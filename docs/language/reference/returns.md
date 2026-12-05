# Return values

Return values, multiple returns, named returns and `#must`.

## Return types

Every procedure must declare its return type or types. [@reddit-2024-07-05-does-jai-support-return-type-inference-lbqw915]

A return type may be written as `$` followed by a compile-time expression, such as `-> $32`. [@jblow-stream-2021-07-04-aggro-situation, 1:20:53]

Declaring `-> float` in a procedure signature gives the procedure a `float` return value. [@jblow-stream-2020-06-22-programming-player-turning-transaction-system-2, 1:39:48]

A procedure may name a struct as its return type. [@judah-2024-07-03-random-compile-time-bindings-generator-jai, 0:46:51]

An array with a length known at compile time can be returned from a procedure. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 2:28:01]

A procedure may return a type that declares a variable only when the procedure runs at compile time or is polymorphic, which makes the type known at compile time. [@jblow-stream-2021-03-22-compiler-fixnado, 3:04:38]

Returning a struct by value gives the caller a shallow copy. [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7]

A procedure returns an l-value indirectly, as a pointer to that value. [@jblow-stream-2020-12-04-more-kompilerkleanup, 0:33:15]

## Multiple return values

A procedure can return several values. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:37:35]

The compiler sets no fixed upper bound on the number of return values, but an extremely large number may cause compilation to fail. [@jblow-stream-2019-09-04-building-flatpaks-cmake-ninja-graalvm-docker, 1:16:42]

Several return types may be written as a parenthesized list after `->`, or without parentheses separated by commas. [@reddit-2022-05-23-some-questions-about-jai-i9os9wj] [@reddit-2020-08-26-nonnull-pointers-g2wkok6]

```jai
-> (int, int)
```

A call that returns several values cannot be the whole argument list of another call. [@reddit-2023-02-10-transcript-december-2022-qa-j7ybd7v]

```jai
f(one_two());
```

Returning several values through a chain of procedure returns is not supported. [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 0:31:30]

## Named return values

Return values can be given names, a name is bound to its return value, and a named return value is assigned through its name. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:03:17] [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 0:45:36]

A return value does not need a name. [@jblow-stream-2023-07-21-quality-craftsmanship, 1:42:23]

Multiple named return values are listed in parentheses after `->`. [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 0:53:06]

```jai
-> (blocked: bool, corner_turbulence: bool, skew_turbulence: bool, skew_turbulence_pos: Vector3)
```

A named return value can have a default value, written after its type. [@jblow-stream-2021-11-21-cutting-down-trees, 1:28:58]

```jai
get_screen_index :: (manager: *Entity_Manager, position: Vector3) -> (screen_index: s32, screen_1: s32 = 0, screen_j: s32 = 0)
```

Return declarations with default values may use array literals and array types. [@jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems, 0:32:32]

## Return statements

A `return` with no operand exits the procedure that contains it. [@jblow-stream-2025-03-29-buying-melania-coin, 1:24:48]

In a procedure with one return value, `return` can take that value directly as its operand. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:08:05]

When every return value carries a name, `return` may be written without values. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:13:30]

Named return values can be returned together as a comma-separated list. [@jblow-stream-2023-09-07-late-night-tired-sokoban-error-log, 0:50:40]

A `return` may leave out return values that have default values. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 1:46:23]

Return values may not contain `#run` blocks. [@jblow-stream-2025-03-19-overtime-contingency-protocol, 1:08:58]

## Receiving return values

One declaration can bind several returned values to several variables. [@jblow-stream-2025-11-27-fast-travel, 0:04:57]

```jai
screen_center, room_x0, room_x1 := get_camera_target_position_for_single_subroom(manager, hero_position);
```

Several returned values are mapped one by one onto separate declarations, and are not packed into a tuple. [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 0:28:11]

The type of a variable that receives a return value is inferred from that value's type. [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 0:37:37]

From a procedure that returns several values, the caller can use only the first one. [@reddit-2023-02-10-transcript-december-2022-qa-j7ybd7v]

## Return-path checks

The compiler warns when a control path through a procedure ends without returning a value, checking every branch of each `if`. [@jblow-stream-2025-07-14-compiler-game-programming, 1:45:00] [@jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai, 2:30:04]

A statement that follows a `return` within one block produces a compiler warning. [@jblow-stream-2020-12-04-compiler-lets-do-math-functions-then, 4:33:44]

## Errors

A declaration that receives more values than a procedure returns is reported as an error, and a single returned value does not fill several names. [@jblow-stream-2022-03-13-ui-situation-aw6p0qyyze0, 3:20:37] [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 3:42:15]

A `return` that leaves out a value the procedure declares is a compile error. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 4:10:02]

Giving a single value to `return` in a procedure with no return values is an error. [@jblow-stream-2022-07-18-line-must-be-drawn-here, 0:16:28]

When a procedure declared to return `s32` yields a `float`, the compiler reports a number mismatch. [@jblow-stream-2021-07-04-aggro-situation, 1:28:26]

## Macro returns

Within an `#expand` macro, `return,invoker` leaves the procedure that called the macro, with the `invoker` modifier attached to `return`. [@corpus-commits-2026-12-04-fixes-jai-version-kevinw-sgpu] [@corpus-commits-2026-12-04-update-jai-syntax-highlighting-version-version-focus-editor]

Values for the statement follow the modifier, as in `return,invoker false;`. [@corpus-commits-2026-12-04-3-remove-extra-dot-syntax-dbechrd-jai] [@corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel]

The value list may be spread over several lines. [@corpus-commits-2026-12-04-use-new-macro-stuff-irvingwash-metal]

The statement can also form the body of a postfix `if`. [@corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel]

The `all return` statement is produced by a macro that uses metaprogramming. [@valigo-2025-10-22-advanced-jai-metaprogramming, 2:04:34]

```jai
all return
```

## `#must`

The `#must` directive on a declaration sets a flag that the declaration's result must be received, and on a procedure it stops callers from discarding its results. [@jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe, 0:17:02] [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 0:41:04]

The `#must` annotation may be placed after a procedure's return type. [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 4:42:00]

```jai
platform_init :: (window: HWND) -> success: bool #must {
```

A procedure marked `#must` can be passed to a compile-time parameter of another procedure. [@reddit-2022-08-20-some-new-questions-about-jai-il2z0dj]

```jai
foo :: ($f : (u32)->u32, a : u32) -> u32 { return f(f(a)); }
add3 :: (a : u32) -> u32 #must { return a + 3; }
foo(add3, 0)
```

A call to a `#must` procedure inside `#ifx` does not produce a spurious error. [@jblow-stream-2021-06-29-delivering-value-people, 2:05:04]

Enforcement of `#must` happens at code generation, not in the type-checking pass. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 0:57:29]

Code that temporarily breaks `#must` while macro arguments are passed is accepted, but generated output that breaks it is an error. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 0:57:29]

The compiler applies `#must` checks to the return values produced by macro expansion. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 0:57:29]
