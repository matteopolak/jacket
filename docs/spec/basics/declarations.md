# Variable declarations

Variable declarations, compound declarations, order and globals.

## Declaration forms

A declaration ties a name to a value. A variable declaration lists the name, then a colon, the type, an equals sign and the initial value. Without the type, the compiler takes it from the value. A C-style declaration such as `int x = 5;` is an error, and the message suggests `x: int = 5;`.[1][2][3][4]

A declaration may also give only the type, as `name: type;`. The example below declares an integer named `cbp` with no initial value written, so it starts at zero.[5][6]

```jai
cbp: int;
```

A declaration may state the type and supply the initial value together. The example below declares an integer named `foo` with the value 5.[7]

```jai
foo : int = 5;  // an integer
```

## Type inference

The `:=` form declares a variable, initializes it and infers its type from the initializer. The initialization happens at run time, and the variable's type stays fixed afterwards. The example below declares `length_max` with `:=`, so its type follows the right-hand expression.[8][9][10][11][12]

```jai
length_max := settings.squares_per_screen_x * 6;
```

Once `:=` has declared a variable, `=` gives it a new value. The example shows `old` declared from `root_size` and then assigned `sub`.[13]

```jai
old := root_size;
old = sub;
```

## Mutable and immutable declarations

The `:=` form declares a variable and `::` declares a constant. With nothing between the colons, or between the colon and the equals sign, the type is inferred.[14][15]

A declaration with a second colon in place of the equals sign, as in `name : type : value`, defines a compile-time constant, whose value must be known during compilation. Outside imperative code, a declaration accepts only values that can be computed at compile time.[16][17][18][19][20][21]

## Compound declarations

A declaration with several identifiers on its left side is a compound declaration. Comma-separated forms accept any number of names rather than a fixed count. A single expression can initialize several newly declared variables in one statement, and a procedure that returns several values can be the source of that expression.[22][23][24][25]

A compound declaration starts with a comma-separated list of names. The compiler splits it into one declaration per name during type checking.[26][27][28][29][30]

## Initial values

A declaration without a right-hand expression initializes its variable to the default value of its type. A local variable is initialized unless it is explicitly marked as uninitialized.[31][32][33]

Declaring a struct variable applies the struct's default values. A variable cannot be used before its declaration. A declaration with neither a type nor an initial value is an error.[34][35][36]

## Scope

A variable belongs to the scope where it is declared and lasts until that scope ends. A declaration in a nested scope may hide an outer variable with the same name.[37][38][39]

An `if` condition cannot declare a variable. A `while` condition can; see [control flow](../statements/control-flow.md).[40][41]

## Declaration order

Top-level declarations are not processed in source order, so their names can be used before the line that declares them. Moving a top-level declaration within a file causes no error. A top-level declaration may depend on one in any file of the program.[42][43][44][45][46][47]

In imperative code, using a variable before its declaration is an error. Procedures need no forward declarations. A procedure may call another procedure that a metaprogram adds later.[48][49][50]

## Globals

The top level of a source file may hold constants, variables, enums, structs and procedures, and declarations can be private to their file. Assigning to an imported constant is an error. A global variable has a constant address; a local variable does not.[51][52][53][54]

A `#run` directive or a metaprogram can add new global variables. Globals used during compilation are reset, so a value a global held at compile time is not kept for run time.[55][56][57]

## Redeclaration

Declaring a name twice in one scope, in a procedure or at file scope, is an error: `x is already declared in this scope`. An inner scope may reuse an outer name and hide it.[58]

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
[40]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 1:20:01
[41]: @jblow-stream-2021-03-22-making-gains 4:17:38
[42]: @wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals 1:11:11
[43]: @jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well 1:39:07
[44]: @jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff 3:24:22
[45]: @jblow-stream-2019-01-29-big-compiler-refactor-xldkdwrwuym 0:17:13
[46]: @jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove 0:56:39
[47]: @jblow-2017-02-04-livestream-compiler-debugging 0:02:08
[48]: @jblow-stream-2022-01-01-making-value-people 1:52:58
[49]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 0:18:47
[50]: @wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals 0:00:04
[51]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 1:23:00
[52]: @jblow-stream-2021-08-26-juicing-2 0:43:57
[53]: @jblow-stream-2019-09-04-compiler-big-structural-changes 1:45:50
[54]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:39:24
[55]: @jblow-stream-2020-12-03-programming-4 0:21:35
[56]: @jblow-stream-2019-01-29-animation-enhancements-variables-turning-change 1:52:07
[57]: @jblow-stream-2019-01-29-animation-enhancements-variables-turning-change 1:52:14
[58]: @valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part 1:16:24
