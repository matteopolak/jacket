# Variable declarations

Variable declarations, compound declarations, order and globals.

## Declaration syntax

A declaration associates a name with a value. [@jblow-2015-04-09-rewriting-dependency-system, 0:14:34]

A declaration whose name is null binds nothing. [@jblow-stream-2019-01-29-big-compiler-refactor-hkdsddggom4, 0:40:17]

In a variable declaration, the name comes first, followed by a colon, the type, an equals sign and the value. [@absolute-bajoding-2026-11-19-how-declare-variables-jai, 0:00:05]

An explicitly typed declaration with an initial value is written as shown below. [@reddit-2020-05-01-jai-faq-gbp7bv]

```jai
foo : int = 5 // is an integer
```

A declaration may give a name and a type without a value. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 2:30:16]

```jai
cbp: int;
```

A semicolon is not required to end a declaration. [@jblow-stream-2019-01-29-compiler-bug-fixin-5b0q3yi2jzy, 2:12:09]

## Type inference

When the type is omitted, it is inferred from the value. [@absolute-bajoding-2026-11-19-how-declare-variables-jai, 0:00:18]

With the type omitted, the colon can be written as `::` or as `:=`, and a declaration with two colons and no type between them uses type inference. [@reddit-2024-12-19-minor-syntax-question-m2v3di7] [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-6, 0:12:47]

With `:=`, the type is taken from the value, and the value is assigned at runtime. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:48:39] [@jblow-stream-2025-12-14-late-night-bugfixation, 0:04:13]

## Default values

Without a value, the variable is set to the default value of its type. [@jblow-2019-08-13-refactoring-portions-code-generator, 0:06:43]

## Compile-time constants

Writing a colon in place of the equals sign declares a compile-time constant, whose value must be fully determined at compile time. [@absolute-bajoding-2026-11-19-how-declare-variables-jai, 0:01:03] [@absolute-bajoding-2026-11-19-how-declare-variables-jai, 0:01:12] [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:39:17]

Non-imperative declarations can be initialized only with constant values. [@jblow-stream-2025-07-24-maybe-few-chill-compiler-things-i, 0:27:12]

## Reassignment and type

Once declared with `:=`, a variable can be reassigned using `=`. [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:09:08]

```jai
old := root_size;
old = sub;
```

The type of a variable cannot be changed after it is declared. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:04:31]

## Compound declarations

A declaration with several identifiers on its left side is a compound declaration. [@jblow-stream-2023-06-30-compiler-plus-ice-cream, 0:41:38]

The names are separated by commas and come before the operator. [@jblow-stream-2019-09-04-compiler-big-structural-changes, 0:05:43]

A compound declaration can take several names from a procedure that returns several values, as shown below. [@valigo-2026-06-16-power-simplicity-jai, 0:22:05]

```jai
A B C equals foo
```

The compiler splits a compound declaration into one declaration per identifier. [@jblow-stream-2023-06-30-compiler-plus-ice-cream, 0:41:27] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:48:03]

The splitting happens once the declaration reaches type checking. [@jblow-stream-2023-06-30-compiler-plus-ice-cream, 0:41:45]

The rewrite produces an ordinary declaration, after which a second declaration extracts values from the first. [@jblow-stream-2019-01-29-game-engine-programming-animation-control, 1:11:18]

The right-hand side of a compound declaration may be inferred while types are being determined. [@jblow-stream-2021-11-12-late-night-compiler-tweaks, 0:17:29]

## Declaration order

Top-level declarations are not processed in the order they appear in the source. [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 1:48:01]

A top-level declaration may depend on a name declared in another file. [@jblow-2017-02-04-livestream-compiler-debugging, 0:02:08]

Moving a declaration within its file does not, on its own, break the program. [@jblow-stream-2019-01-29-big-compiler-refactor-xldkdwrwuym, 0:17:13]

A procedure can call another procedure that is still undefined when a metaprogram inserts it later. [@wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals, 0:00:04]

Forward declarations are not used in Jai. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 0:18:47]

## Scope

The declaration of a variable is part of the scope where it appears. [@jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source, 0:09:41]

A local declaration usually shadows a declaration of the same name in an outer scope. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag, 0:33:24]

Type definitions and other declarations are permitted in every scope. [@jblow-stream-2019-01-29-game-engine-programming-animation-control-4, 0:11:50]

Variable declarations go in the statements part of a block. [@jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup, 1:20:01]

A declaration cannot appear in the condition of an if, a for, a while, or a do while. [@jblow-stream-2021-03-22-making-gains, 4:17:38]

## Local variables

A variable defined in a procedure stays active until the procedure ends, and its storage is released automatically when the procedure returns. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:23:56] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:24:13]

A local variable receives an initial value unless it is declared explicitly uninitialized. [@jblow-stream-2019-01-29-compiler-debugging-simplification-7, 1:00:42]

A struct variable placed on the stack triggers its implicit constructor. [@jblow-2017-02-06-game-engine-programming-drop-down-console-dtu8jtguq3y, 3:55:26]

A local variable has no fixed address. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:39:24]

A name placed in a procedure's constants block can be seen from every other scope inside that procedure. [@jblow-stream-2021-11-30-documentapalooza-day-2, 2:58:41]

In release builds, a variable that is never used may be removed along with its assignment. [@jblow-2018-06-06-compiler-demo-small-features-improvements, 0:54:37]

## Global variables

The top level of a source file may hold procedures, enums, struct types, data, global variables, and constants. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:23:00]

Global variables have a fixed address. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:39:24]

A global modified at compile time does not keep that value at run time, since the compiler clears all globals. [@jblow-stream-2019-01-29-animation-enhancements-variables-turning-change, 1:52:07]

The compiler also clears global state when it runs `run` directives. [@jblow-stream-2019-01-29-animation-enhancements-variables-turning-change, 1:52:14]

## Errors

A declaration with neither a type nor a value is rejected during type inference. [@jblow-2014-11-09-default-values-explicit-uninitialization-part-1, 0:08:06]

Reading a declaration before it has been initialized is disallowed. [@jblow-stream-2019-09-04-compiler-restructuration, 1:42:03]

Using a variable ahead of its declaration is an error. [@jblow-stream-2022-01-01-making-value-people, 1:52:58]

Writing to an imported symbol with global storage is an error. [@jblow-stream-2019-09-04-compiler-big-structural-changes, 1:45:50]

C-style declarations are rejected by the compiler, which suggests the Jai form instead. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 1:20:54]

Redeclaration handling is not implemented in the compiler. [@valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part, 1:16:24]
