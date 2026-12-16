# Variable declarations

Variable declarations, compound declarations, order and globals.

## Declaration forms

Each declaration ties an identifier to a value. A variable declaration lists the name first, followed by a colon, the type, an equals sign, and the initial value. Leaving out the type makes the compiler take it from the value. C-style declarations are refused, and the compiler should propose the Jai form in their place (jaic does not yet: see `negative/declarations-c-style-suggestion`). [@jblow-2015-04-09-rewriting-dependency-system, 0:14:34] [@absolute-bajoding-2026-11-19-how-declare-variables-jai, 0:00:05] [@absolute-bajoding-2026-11-19-how-declare-variables-jai, 0:00:18] [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 1:20:54]

A variable declaration may take the form `name: type;`. The compiler reports that a semicolon is expected after a declaration when a struct declaration has none. The example below declares an integer named `cbp` with no value. [@jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe, 1:12:35] [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 2:30:16]

```jai
cbp: int;
```

A declaration may state the type and supply the initial value together. The example below defines an integer named `foo` with the value 5. [@reddit-2020-05-01-jai-faq-gbp7bv]

```jai
foo : int = 5 // is an integer
```

## Type inference

The `:=` form declares a variable and initializes it, and the variable's type is inferred from the initializer. The inferred type is almost always that of the right-hand expression. The initialization is a runtime assignment, and a variable's type stays fixed after it is declared. The example below declares `length_max` with `:=`, so its type follows the right-hand expression. [@jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax, 0:09:07] [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:48:39] [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:04:31] [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:09:02] [@jblow-stream-2025-12-14-late-night-bugfixation, 0:04:13]

```jai
length_max := settings.squares_per_screen_x * 6;
```

Once `:=` has declared a variable, `=` gives it a new value. The example shows `old` declared from `root_size` and then assigned `sub`. [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:09:08]

```jai
old := root_size;
old = sub;
```

## Mutable and immutable declarations

The `:=` form declares a mutable variable, and `::` declares an immutable one. Using `::` with no type between the colons means the type is inferred. [@handmade-deciding-upon-odins-general-declaration-syntax-hmn-02] [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-6, 0:12:47]

A declaration that puts its value after a colon, not after an equals sign, defines a compile-time constant. The variable's value is required to be known during compilation. The colon may be written beside the variable name or beside the type in the declaration. A non-imperative declaration accepts only constant values as its initial value. [@absolute-bajoding-2026-11-19-how-declare-variables-jai, 0:01:03] [@absolute-bajoding-2026-11-19-how-declare-variables-jai, 0:01:12] [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:39:17] [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:39:03] [@jblow-stream-2025-07-24-maybe-few-chill-compiler-things-i, 0:27:12] [@jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems, 0:07:16]

## Compound declarations

A declaration with several identifiers on its left side is a compound declaration. Comma-separated forms accept any number of names rather than a fixed count. A single expression can initialize several newly declared variables in one statement, and a procedure that returns several values can be the source of that expression. [@jblow-stream-2023-06-30-compiler-plus-ice-cream, 0:41:38] [@jblow-2015-03-10-arguments-return-values, 0:42:03] [@jblow-2015-03-10-arguments-return-values, 0:38:04] [@valigo-2026-06-16-power-simplicity-jai, 0:22:05]

A compound declaration begins with a comma-separated sequence of names and desugars into multiple individual declarations. Each name becomes a simple declaration of its own. The typer, not the parser, performs the desugaring when the declaration enters type checking. [@jblow-stream-2019-09-04-compiler-big-structural-changes, 0:05:43] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:48:03] [@jblow-stream-2023-06-30-compiler-plus-ice-cream, 0:41:45] [@jblow-stream-2021-11-12-late-night-compiler-tweaks, 0:17:19] [@jblow-stream-2023-06-30-compiler-plus-ice-cream, 0:41:27]

## Initial values

A declaration without a right-hand expression initializes its variable to the default value of its type. A local variable is initialized unless it is explicitly marked as uninitialized. [@jblow-2019-08-13-refactoring-portions-code-generator, 0:06:43] [@jblow-2019-08-13-refactoring-portions-code-generator, 0:06:19] [@jblow-stream-2019-01-29-compiler-debugging-simplification-7, 1:00:42]

Declaring a struct on the stack runs that struct's implicit constructor. A declaration cannot be referenced before it is initialized. A declaration that gives neither an explicit type nor an initial value is rejected during type inference. [@jblow-2017-02-06-game-engine-programming-drop-down-console, 3:55:26] [@jblow-stream-2019-09-04-compiler-restructuration, 1:42:03] [@jblow-2014-11-09-default-values-explicit-uninitialization-part-1, 0:08:06]

## Scope

A variable is tied to the scope where it is declared. A variable declared inside a procedure remains in effect until the procedure finishes. Writing a name followed by a colon creates a fresh variable, which may hide an existing variable with the same identifier. A variable placed in the `constants block` is visible from every other scope in the procedure. [@jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source, 0:09:41] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:23:56] [@jblow-2017-07-27-animation-control-6, 0:24:39] [@jblow-stream-2021-11-30-documentapalooza-day-2, 2:58:41]

A variable declaration is not admitted among a block's declarations and belongs in the statement part of the block. An `if` condition cannot hold a declaration. A `while` condition can (see control flow). [@jblow-stream-2019-01-29-game-engine-programming-animation-control-4, 0:11:50] [@jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup, 1:20:01] [@jblow-stream-2021-03-22-making-gains, 4:17:38]

## Declaration order

Top-level declarations are not processed in source order, and declarations in a declarative scope need not appear in order for their names to be used. Changing where a declaration sits inside one file, by itself, causes no error. A top-level declaration may depend on a declaration located in any file of the program, and the compiler resolves that dependency. [@wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals, 1:11:11] [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 1:39:07] [@jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff, 3:24:22] [@jblow-stream-2019-01-29-big-compiler-refactor-xldkdwrwuym, 0:17:13] [@jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove, 0:56:39] [@jblow-2017-02-04-livestream-compiler-debugging, 0:02:08]

Using a variable before its declaration is an error that the compiler reports. Forward declarations are absent from the language. A function may call another function that a metaprogram adds later, even though that function is not yet defined. [@jblow-stream-2022-01-01-making-value-people, 1:52:58] [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 0:18:47] [@wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals, 0:00:04]

## Globals

The top level of a source file may hold global constants, variables, enumerations, data, struct types, and procedures. File-scoped declarations are supported. An assignment to an imported symbol held in global storage is rejected with an error. Global variables have a constant address, whereas a local variable does not have a constant address. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:23:00] [@jblow-stream-2021-08-26-juicing-2, 0:43:57] [@jblow-stream-2019-09-04-compiler-big-structural-changes, 1:45:50] [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:39:24]

Code introduced by a `#run` directive or a metaprogram can define new global variables. The compiler clears globals used during compilation, so a value that a global held at compile time is not kept for runtime. [@jblow-stream-2020-12-03-programming-4, 0:21:35] [@jblow-stream-2019-01-29-animation-enhancements-variables-turning-change, 1:52:07] [@jblow-stream-2019-01-29-animation-enhancements-variables-turning-change, 1:52:14]

## Redeclaration

Declaring a name twice in one scope, in a procedure or at file scope, is an error: `x is already declared in this scope`. An inner scope may reuse an outer name and hide it. [@valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part, 1:16:24]
