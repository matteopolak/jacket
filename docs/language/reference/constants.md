# Constants

Constant declarations, compile-time constants and `#is_constant`.

## Declaration forms

Jai declares a compile-time constant with `::`. [@jblow-stream-2022-03-13-ui-situation-aw6p0qyyze0, 2:16:42]

```jai
NUM_COLUMNS :: 4;
```

A declaration written with `::` is constant even when it refers to other declarations. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:37:34]

A `::` declaration may also give its constant an explicit type. [@jblow-stream-2025-04-19-ball-passing, 1:15:36]

Constants may also use the form `NAME : type : value`, in which the second colon follows the type and no equals sign appears before the value. [@jblow-stream-2025-02-11-ocean-man, 1:16:20] [@valigo-2026-05-19-world-not-ready-jai, 0:02:26]

```jai
MARGIN_X : s32 : 7;
```

A `$` may precede the type in such a declaration. [@jblow-stream-2025-12-14-late-night-bugfixation, 0:04:13]

```jai
SQUARES_PER_SEGMENT : $32 : 20;
```

## Type of a constant

A constant whose defining expression introduces a new type has the type `type`. [@jblow-stream-2019-09-04-compiler-cleanups-restructurings, 1:35:45]

A numeric constant's type may be inferred from a call argument. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2, 2:22:40]

## Value and placement

The value of a declaration marked constant must itself be constant, and the compiler rejects a declaration marked constant whose value is not constant. [@jblow-stream-2019-01-29-compiler-programming-2, 1:47:00] [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 2:58:05]

Within an imperative scope, a constant declaration can sit at the bottom of that scope or at any other position in it. [@jblow-stream-2023-07-20-compiler-situation, 1:24:38]

Timeliness does not apply to constant expressions, so a procedure may refer to a constant above the point where it is declared. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:44:58]

## Compile-time evaluation

Any value that is known during compilation is constant-folded by the compiler. [@jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features, 0:12:10]

Strings and arrays may be constant-folded, but a member read from a struct literal does not qualify as a constant expression. [@jblow-stream-2025-02-20-compiler-work, 1:00:45]

A procedure can state that a value must be known during compilation, so the value can be used in a later constant expression. [@jblow-stream-2019-01-29-compiler-demo, 0:20:52]

## Use of constants

Constants may hold static values, enums, structs and procedures. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:30:24]

Every use of a constant's name is replaced by its value during compilation. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:21:04]

The value of a constant is fixed and cannot be changed. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:29:32]

Because constants are found by lookup in scope, a procedure can use one without it being passed in. [@jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai, 3:43:45]

Global constants are visible across the whole file in which they are declared, and to the files that file loads. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:23:36]

## The `is_constant` builtin

The built-in `is_constant` tells whether a given expression is constant during compilation. [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:08:28]

For a fixed array `S1` cast to bool, `is_constant` returns true, and for a runtime array `S2` cast to bool it returns false. [@jblow-stream-2019-01-29-compiler-demo, 0:19:59]

## Errors

When a non-constant declaration occurs at a point that requires a constant, the compiler reports an error. [@jblow-2018-01-07-bug-fix-program-print-work, 0:00:36]
