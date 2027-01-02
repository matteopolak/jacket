# Types

Types are values of the type `Type`, and every constant, variable and expression has one that is fixed during compilation.

## Types as values

Every type is itself a value of type `Type`, including `Type`, so a procedure can take a type as an argument, an array can hold types, and a variable can store one, such as `s32`.[1][2][3][4]

A value's type fixes its representation and the operations allowed on it. The language is statically typed: the type of every constant, variable and expression is fixed during compilation. Code that runs at compile time can compute a type, and a declaration can then use it.[5][6][7][8][9]

While the program runs, a `Type` value identifies one of the types the compiler made. The program cannot create types at run time, although it can build and fill in a `Type_Info` that matches none of them.[10][11][12][13][14]

## Type declarations

A name is given to a type with `::`, so that with `int` on the right the name is bound to that type. The type position of a declaration must hold a constant type.[15][16][17][18][19]

```jai
Pid :: u32;
```

Struct types are written with `struct` and braces around the members, and a variable initialized with a struct value takes that struct as its type.[17][18][19]

```jai
Lily_Move_Info :: struct {
    lily: *Lily;
    target_position: Vector3;
}
```

## Anonymous types

A type need not have a name: anonymous struct and enum types can be passed around as type values.[2][20][21]

## Type identity

Type checking compares types, not names, so two types that happen to share a name are not compatible, while an alias is the same type as what it names. There are no type classes.[22][23][24][25]

## Type expressions

The compiler knows from where an expression appears whether it is a type, even when the type is declared later. `#type` before a procedure type marks it as a type rather than the start of a procedure.[26][27][28]

## Built-in types

Integers, floating-point numbers, procedures, arrays and pointers are types, as structs are. The operand of `size_of` is a type, so `size_of(x)` of a variable is an error.[29][30]

## Integer types

The name `int` is an alias for `s64`. An integer widens implicitly to a type that can hold all its values, so integers of different types can be combined when one converts to the other. An integer, literal or variable, combined with a floating-point value in a binary operator is converted to the floating-point type.[31][32][33] A float literal takes no `F` suffix.[34]

### Signedness

Arithmetic between signed and unsigned integers is checked strictly, and values of an unsigned type are never below zero.[35][36]

## Overflow

Arithmetic overflow checks are off unless a build turns them on, and a result that does not fit then wraps. Wrapping is a defined result rather than undefined behavior.[37][38]

## Booleans

The `bool` values are `true` and `false`, and the operators `!`, `&&` and `||` work on them. Adding a `bool` to an integer is an error.[39][40][41][42]

An integer literal does not initialize a `bool`, so this declaration is an error.[43]

```jai
value: bool = 0;  // error: type mismatch
```

## The `Any` type

An `Any` holds a value of any type, decided at run time: the same variable can hold a string and later a number.[44][45]

An `Any` is a struct of two members: `type`, a pointer to type information, and `value_pointer`, a `*void` to the value.[46][47][48]

Any value converts implicitly to `Any`, and a procedure with an `Any` parameter is not polymorphic.[49][50] An `Any` made from a variable, a member, an array element or a dereferenced pointer points at it, so writing through the `Any` changes it, whatever the other arguments of the call do; any other value is pointed at in a temporary. A parameter of another type still takes the value the variable had before the calls in the arguments after it ran.

## Distinct types

A distinct type declared over `u32` is not implicitly converted to or from `u32`, but numeric literals convert implicitly to it.[51]

```jai
Handle :: #type, distinct u32;
a: Handle = 5;
```

Values that are not literals never convert implicitly to `Handle`, so `cast` must be used. Applying `cast` to a string literal with a distinct type over `string`, as in `cast(Filename) "*/cake"`, yields a value of that type. Built-in arithmetic operators accept a distinct integer together with integer literals, without a cast.[51][52]

## isa types

A type declared `#type,isa T` converts implicitly to `T`, but `T` does not convert back, and two `isa` types of the same base do not convert to each other. For example, `Velocity3` and `Position3` declared as `isa Vector3` both convert to `Vector3`, and neither converts to the other.[51][52]

## Type restrictions

If an argument's type does not satisfy a parameter's type restriction, the compiler reports an error.[53]

## Extensions

[Distinct type extensions](../extensions/distinct-type-extensions.md): `#from` on a distinct integer type.

[1]: @steven-mccauley-2026-11-22-learning-jai-programming-episode-5 0:31:25
[2]: @jblow-stream-2019-01-29-compiler-progress-report-demo 0:55:42
[3]: @valigo-2025-02-28-bootstrapping-my-jai-opengl-loader 1:33:11
[4]: @valigo-2025-02-28-bootstrapping-my-jai-opengl-loader 1:33:01
[5]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:01:50
[6]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:04:21
[7]: @jblow-stream-2019-01-29-libraries-discussion 1:24:00
[8]: @valigo-2026-05-19-world-not-ready-jai 0:14:35
[9]: @jblow-stream-2021-09-20-value-4 1:29:33
[10]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 3:30:52
[11]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 3:32:54
[12]: @reddit-2021-03-29-soa-memory-layout-still-focus-jai-gsqmqbi
[13]: @jblow-clips-2026-10-19-why-cs-typedef-makes-parsing-harder 0:06:30
[14]: @jblow-2022-12-21-programming-language-q-december-2022 0:23:26
[15]: @jblow-2018-07-29-game-engine-programming-undo-system-improvements 1:43:32
[16]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 0:51:47
[17]: @handmade-deciding-upon-odins-general-declaration-syntax-hmn-02
[18]: @jblow-stream-2025-09-29-kick-out-jams 0:12:45
[19]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings 1:35:31
[20]: @jblow-stream-2021-03-21-compiler-attacc-bacc-end-2 0:00:27
[21]: @hn-2023-09-03-focus-simple-fast-text-editor-written-37369342
[22]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 1:56:07
[23]: @jblow-stream-2021-12-10-documenting-continued 2:57:50
[24]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 2:22:20
[25]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg 0:48:57
[26]: @wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks 2:14:31
[27]: @jblow-2015-04-09-rewriting-dependency-system 0:40:17
[28]: @reddit-2022-09-30-questions-about-jai-pt-3-iqitir7
[29]: @jblow-stream-2021-05-08-how-make-gems-hover-stuff 1:44:11
[30]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 2:25:36
[31]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:43:59
[32]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38mp3
[33]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:35
[34]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 1:54:36
[35]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line-twqxtf7vfzk 1:49:50
[36]: @jblow-stream-2025-03-28-late-night-overhead-map-club 1:05:00
[37]: @jblow-stream-2023-09-16-nightpiler 1:31:03
[38]: @x-2023-08-26-1695482639350907300
[39]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:05:01
[40]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:05:11
[41]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:05:16
[42]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line 1:43:24
[43]: @jblow-stream-2021-03-25-crank-session-lets-make-bytecode-debugger 2:22:47
[44]: @jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info 0:24:54
[45]: @tsoding-daily-2026-06-11-stealing-ideas-from-nixos 0:10:22
[46]: @jblow-2015-02-12-demo-run-time-compile-time-type 0:12:34
[47]: @jblow-2015-05-08-replacing-printf-part-3 1:39:35
[48]: @tsoding-daily-2026-06-11-stealing-ideas-from-nixos 0:11:46
[49]: @jblow-2015-02-12-demo-run-time-compile-time-type 0:12:48
[50]: @jblow-2017-07-23-demo-implicit-polymorphism-stronger-type-info 0:20:49
[51]: @jblow-stream-2021-11-27-blast-processing 1:40:42
[52]: @jblow-stream-2021-11-27-blast-processing 0:02:02
[53]: @jblow-2016-03-17-demo-structs-parameters 0:09:26
