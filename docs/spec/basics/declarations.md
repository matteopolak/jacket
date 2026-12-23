# Variable declarations

Variable declarations, compound declarations, order and globals.

## Declaration forms

Each declaration ties an identifier to a value. A variable declaration lists the name first, followed by a colon, the type, an equals sign, and the initial value. Leaving out the type makes the compiler take it from the value. C-style declarations are refused, and the compiler should propose the Jai form in their place (jaic does not yet: see `negative/declarations-c-style-suggestion`).[1][2][3][4]

A variable declaration may take the form `name: type;`. The compiler reports that a semicolon is expected after a declaration when a struct declaration has none. The example below declares an integer named `cbp` with no value.[5][6] The name comes before the type: `int x = 5;` is an error that suggests `x: int = 5;`.

```jai
cbp: int;
```

A declaration may state the type and supply the initial value together. The example below defines an integer named `foo` with the value 5.[7]

```jai
foo : int = 5 // is an integer
```

## Type inference

The `:=` form declares a variable and initializes it, and the variable's type is inferred from the initializer. The inferred type is almost always that of the right-hand expression. The initialization is a runtime assignment, and a variable's type stays fixed after it is declared. The example below declares `length_max` with `:=`, so its type follows the right-hand expression.[8][9][10][11][12]

```jai
length_max := settings.squares_per_screen_x * 6;
```

Once `:=` has declared a variable, `=` gives it a new value. The example shows `old` declared from `root_size` and then assigned `sub`.[13]

```jai
old := root_size;
old = sub;
```

## Mutable and immutable declarations

The `:=` form declares a mutable variable, and `::` declares an immutable one. Using `::` with no type between the colons means the type is inferred.[14][15]

A declaration that puts its value after a colon, not after an equals sign, defines a compile-time constant. The variable's value is required to be known during compilation. The colon may be written beside the variable name or beside the type in the declaration. A non-imperative declaration accepts only constant values as its initial value.[16][17][18][19][20][21]

## Compound declarations

A declaration with several identifiers on its left side is a compound declaration. Comma-separated forms accept any number of names rather than a fixed count. A single expression can initialize several newly declared variables in one statement, and a procedure that returns several values can be the source of that expression.[22][23][24][25]

A compound declaration begins with a comma-separated sequence of names and desugars into multiple individual declarations. Each name becomes a simple declaration of its own. The typer, not the parser, performs the desugaring when the declaration enters type checking.[26][27][28][29][30]

## Initial values

A declaration without a right-hand expression initializes its variable to the default value of its type. A local variable is initialized unless it is explicitly marked as uninitialized.[31][32][33]

Declaring a struct on the stack runs that struct's implicit constructor. A declaration cannot be referenced before it is initialized. A declaration that gives neither an explicit type nor an initial value is rejected during type inference.[34][35][36]

## Scope

A variable is tied to the scope where it is declared. A variable declared inside a procedure remains in effect until the procedure finishes. Writing a name followed by a colon creates a fresh variable, which may hide an existing variable with the same identifier. A variable placed in the `constants block` is visible from every other scope in the procedure.[37][38][39][40]

A variable declaration is not admitted among a block's declarations and belongs in the statement part of the block. An `if` condition cannot hold a declaration. A `while` condition can (see control flow).[41][42][43]

## Declaration order

Top-level declarations are not processed in source order, and declarations in a declarative scope need not appear in order for their names to be used. Changing where a declaration sits inside one file, by itself, causes no error. A top-level declaration may depend on a declaration located in any file of the program, and the compiler resolves that dependency.[44][45][46][47][48][49]

Using a variable before its declaration is an error that the compiler reports. Forward declarations are absent from the language. A function may call another function that a metaprogram adds later, even though that function is not yet defined.[50][51][52]

## Globals

The top level of a source file may hold global constants, variables, enumerations, data, struct types, and procedures. File-scoped declarations are supported. An assignment to an imported symbol held in global storage is rejected with an error. Global variables have a constant address, whereas a local variable does not have a constant address.[53][54][55][56]

Code introduced by a `#run` directive or a metaprogram can define new global variables. The compiler clears globals used during compilation, so a value that a global held at compile time is not kept for runtime.[57][58][59]

## Redeclaration

Declaring a name twice in one scope, in a procedure or at file scope, is an error: `x is already declared in this scope`. An inner scope may reuse an outer name and hide it.[60]

[1]: @jblow-2015-04-09-rewriting-dependency-system 0:14:34
[2]: @absolute-bajoding-2026-11-19-how-declare-variables-jai 0:00:05
[3]: @absolute-bajoding-2026-11-19-how-declare-variables-jai 0:00:18
[4]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 1:20:54
[5]: @jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe 1:12:35
[6]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 2:30:16
[7]: @reddit-2020-05-01-jai-faq-gbp7bv
[8]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:09:07
[9]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:48:39
[10]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:04:31
[11]: @jblow-stream-2023-07-12-treemap-viewer-part-3 2:09:02
[12]: @jblow-stream-2025-12-14-late-night-bugfixation 0:04:13
[13]: @jblow-stream-2023-07-12-treemap-viewer-part-3 2:09:08
[14]: @handmade-deciding-upon-odins-general-declaration-syntax-hmn-02
[15]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-6 0:12:47
[16]: @absolute-bajoding-2026-11-19-how-declare-variables-jai 0:01:03
[17]: @absolute-bajoding-2026-11-19-how-declare-variables-jai 0:01:12
[18]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-7 1:39:17
[19]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-7 1:39:03
[20]: @jblow-stream-2025-07-24-maybe-few-chill-compiler-things-i 0:27:12
[21]: @jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems 0:07:16
[22]: @jblow-stream-2023-06-30-compiler-plus-ice-cream 0:41:38
[23]: @jblow-2015-03-10-arguments-return-values 0:42:03
[24]: @jblow-2015-03-10-arguments-return-values 0:38:04
[25]: @valigo-2026-06-16-power-simplicity-jai 0:22:05
[26]: @jblow-stream-2019-09-04-compiler-big-structural-changes 0:05:43
[27]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 0:48:03
[28]: @jblow-stream-2023-06-30-compiler-plus-ice-cream 0:41:45
[29]: @jblow-stream-2021-11-12-late-night-compiler-tweaks 0:17:19
[30]: @jblow-stream-2023-06-30-compiler-plus-ice-cream 0:41:27
[31]: @jblow-2019-08-13-refactoring-portions-code-generator 0:06:43
[32]: @jblow-2019-08-13-refactoring-portions-code-generator 0:06:19
[33]: @jblow-stream-2019-01-29-compiler-debugging-simplification-7 1:00:42
[34]: @jblow-2017-02-06-game-engine-programming-drop-down-console 3:55:26
[35]: @jblow-stream-2019-09-04-compiler-restructuration 1:42:03
[36]: @jblow-2014-11-09-default-values-explicit-uninitialization-part-1 0:08:06
[37]: @jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source 0:09:41
[38]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 1:23:56
[39]: @jblow-2017-07-27-animation-control-6 0:24:39
[40]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:58:41
[41]: @jblow-stream-2019-01-29-game-engine-programming-animation-control-4 0:11:50
[42]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 1:20:01
[43]: @jblow-stream-2021-03-22-making-gains 4:17:38
[44]: @wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals 1:11:11
[45]: @jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well 1:39:07
[46]: @jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff 3:24:22
[47]: @jblow-stream-2019-01-29-big-compiler-refactor-xldkdwrwuym 0:17:13
[48]: @jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove 0:56:39
[49]: @jblow-2017-02-04-livestream-compiler-debugging 0:02:08
[50]: @jblow-stream-2022-01-01-making-value-people 1:52:58
[51]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 0:18:47
[52]: @wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals 0:00:04
[53]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 1:23:00
[54]: @jblow-stream-2021-08-26-juicing-2 0:43:57
[55]: @jblow-stream-2019-09-04-compiler-big-structural-changes 1:45:50
[56]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:39:24
[57]: @jblow-stream-2020-12-03-programming-4 0:21:35
[58]: @jblow-stream-2019-01-29-animation-enhancements-variables-turning-change 1:52:07
[59]: @jblow-stream-2019-01-29-animation-enhancements-variables-turning-change 1:52:14
[60]: @valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part 1:16:24
