# Struct literals and initialization

Struct and array literals, initializers and default values.

## Declarations

In `while y := f(x)`, the result of `f(x)` is assigned to `y` and is not tested as a boolean condition. The language has no procedural initializers at file scope. A declaration written with `:=` takes its type from its initializer, as in this declaration.[1][2][3]

```jai
duration := -1.0;
```

## Struct literals

### Forms

A struct literal that names its type has the form `Type.{...}`, and the braces hold the field values. Evaluating it produces a new struct value, and the listed values fill its fields. The parser treats the dot as part of a struct literal when a brace follows it, and otherwise as the dot operator. A literal written as `.{}` does not create a scope. A typed literal with positional values, one of them a cast, is shown below.[4][5][6][7]

```jai
KEYBDINPUT.{0, cast(u16)bind_scan, flags, 0, null}
```

When a declaration fixes the type, the braces need no leading dot. Braces without the dot are also valid on the right of an assignment and as a nested member initializer. They may also be the elements of an array literal.[8]

### Fields

A struct literal may omit the member names, in which case its values are assigned to the members in member order, so each value's position determines its member. Alternatively, a field may be named by a dot placed before its name, followed by its value, and named fields may appear in any order. A literal may assign values to only some members, and each value is stored in its own member's slot. A nested struct field can itself be set by a struct literal.[9][10][11][12][13][14]

### Types

The compiler derives a struct literal's type from the struct type it is paired with, then checks the literal against that type. The syntax does not infer from context whether a literal is meant for `v2` or `v3`. A literal with no written type may be passed as a procedure argument, and the compiler may test it against that procedure's overloads. A struct literal can remain unresolved until its type is bound. Compile-time code cannot inspect the type of an anonymous struct literal.[15][16][17][18][19]

### Constant values

When every data value in a struct literal is constant, the literal is a compile-time constant. A literal with nonconstant members is valid only in imperative code. The expression preceding the braces must be constant-evaluable and must designate a type whose members are known during compilation. An expression inside a struct literal cannot be arbitrary.[20][21][22]

### Errors

The rules for naming members in a struct literal are stricter than those for naming procedure parameters. A struct literal that does not match its expected type may be accepted without an error. While type-checking the literal, the compiler cannot decide whether to report that mismatch.[23][24]

## Array literals

### Forms

An untyped array literal takes the form `[a, b, c]`, with no leading dot. An untyped literal can initialise a typed constant. The older form `.[a, b, c]` with a leading dot is dropped from newer Jai; jaic still accepts it.[25][26]

An array literal can be an element of a typed struct literal, and an array of typed struct literals keeps its type prefix while the struct literals inside it omit the dot. A typed array literal keeps its type before the dot, as in this declaration.[25][8][27]

```jai
typelist := string.["url/url", "text/uri-list", "text/plain", "application/octet-stream"];
```

A dynamic array is declared by the `[..]` form. That form takes the element type after the brackets, as in this declaration.[28]

```jai
moves: [..] string;
```

### Elements

Each value in an array literal is a constant of the element type, and array literals are flat, so they cannot recurse into a tree. The compiler derives an array literal's type from its elements by type-checking them, and it type-checks the literal while resolving whether types match. Array literals with non-constant values were unsupported in Jai; jaic accepts them in imperative code. A literal with fewer elements than the required size is an error.[29][30][31][32][33]

### Overloads

If several overloads accept arrays and the literal's type does not tell them apart, the compiler may require an explicit type for the literal. An array literal whose first element is a procedure type is parsed correctly. An array literal can stay unresolved until the compiler binds its type.[34][35][18]

## Storage of literals

A struct literal whose address is taken, as in `*Vector4.{}`, gives a pointer to writable storage. Each evaluation of the expression builds a new literal, so a write through the pointer never shows in a later evaluation, and two such expressions never share storage. Array literals are allocated in writable global data, with the compiler setting their base address. They are not kept in the read-only data section.[36][37][38]

## Default values

### Member defaults

Default values can be given for any of a struct's members, and they may mix `true` and `false`. Structs with different default values are different types. A member's default is written with `:=` in the struct declaration, and those initial values apply when the struct is initialized, so no separate initialization step is needed.[39][40][41][42][43]

### Initialization

A struct's memory is zeroed by default. Each member is initialized by default unless it is marked uninitialized. A generated initializer sets the declared default values, constants included, when a struct is initialized. A struct initialized with `dummy` takes the struct's default values.[44][45][46][47][48][49]

A whole struct can be cleared, after which individual members can be assigned values. A value declared with `= ---` is left uninitialized, and no default applies to it, as in this declaration.[50][51]

```jai
component: [2] float = ---;
```

An initializer consists of static values, so evaluating it needs no runtime code. A type initializer can describe data that is copied as a memory block from static data instead of executing arbitrary code. Default initializers assign their struct field on their own whenever the struct is initialized. Pointers are dereferenced automatically inside default initializers.[52][53][54][55]

[1]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:20:26
[2]: @jblow-stream-2022-08-03-counter-strike-watch-party 1:48:48
[3]: @jblow-2020-04-13-discussion-puzzle-game-movement-systems-sean 2:18:50
[4]: @valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming 3:26:57
[5]: @jblow-2024-01-26-discussion-casey-muratori-about-how-easy 2:25:23
[6]: @jblow-2024-01-26-discussion-casey-muratori-about-how-easy 2:26:24
[7]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 2:31:33
[8]: @corpus-commits-2026-12-04-3-remove-extra-dot-syntax-dbechrd-jai
[9]: @jblow-stream-2025-03-19-macrodata-refinement 0:22:57
[10]: @andreherman-2026-11-18-pong-from-scratch-jai-1 0:45:40
[11]: @tsoding-daily-2021-07-02-writing-text-editor 1:11:21
[12]: @jblow-2024-01-26-discussion-casey-muratori-about-how-easy 2:25:31
[13]: @jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals 0:04:55
[14]: @andreherman-2026-11-18-pong-from-scratch-jai-1 0:46:00
[15]: @jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-zv5ws7uzja 4:54:05
[16]: @jblow-stream-2021-08-04-harvey-dent-can-we-trust-him 1:03:05
[17]: @jblow-stream-2025-02-26-delivering-value-people 2:17:41
[18]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 2:42:50
[19]: @tsoding-daily-2026-11-14-webdev-jai 0:17:38
[20]: @jblow-stream-2025-03-19-macrodata-refinement 0:22:56
[21]: @jblow-2024-01-26-discussion-casey-muratori-about-how-easy 2:25:43
[22]: @jblow-2019-08-13-refactoring-portions-code-generator 0:29:32
[23]: @jblow-stream-2026-06-18-compilerrrrr 0:04:28
[24]: @jblow-stream-2022-07-28-pressing-keys-computer-keyboard-h8v7kyinbk 0:06:08
[25]: @corpus-commits-2026-12-01-array-syntax-yanchith-editor
[26]: @jblow-stream-value 2:37:57
[27]: @jblow-stream-2022-07-07-bananas-resurrections 3:21:13
[28]: @jblow-stream-2022-06-02-magical-soda-incantation-cam-pwning-boxes 1:51:53
[29]: @reddit-2023-02-10-transcript-december-2022-qa-j7yhgr7
[30]: @jblow-stream-2023-08-23-compiler-short-stream 0:17:49
[31]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 1:07:30
[32]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 1:47:34
[33]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 3:03:56
[34]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 2:24:11
[35]: @jblow-stream-2022-01-01-making-value-people 3:10:40
[36]: @hywlzx/breakout-jai game.jai:43
[37]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 3:30:31
[38]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 2:23:34
[39]: @jblow-stream-2021-12-10-documenting-continued 0:54:14
[40]: @jblow-stream-2022-11-02-lets-write-some-silly-obvious-documentation 1:00:03
[41]: @jblow-stream-2021-11-22-if-jackass 1:30:32
[42]: @andreherman-2026-12-02-space-invaders-from-scratch-sprite-system 0:45:10
[43]: @jblow-stream-2024-09-30-overhead-mappy 0:25:04
[44]: @valigo-2026-05-19-world-not-ready-jai 0:30:26
[45]: @valigo-2025-01-17-releasing-else-return-macros-today 2:14:36
[46]: @jblow-2017-07-10-constructors-destructors 0:16:50
[47]: @jblow-stream-2020-07-23-programming-ocean-antics 3:30:46
[48]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 1:58:18
[49]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 2:12:54
[50]: @jblow-stream-2021-03-24-making-gains-2 3:32:19
[51]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 2:12:58
[52]: @jblow-stream-2019-01-29-compiler-progress-report-demo 1:17:35
[53]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 2:04:36
[54]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 1:16:25
[55]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 0:03:35
