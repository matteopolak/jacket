# Types

Built-in and user-defined types: integers, floats, bool, `Any`, optional, aliases and `size_of`.

## Types as values

Each type has the type `type`, and `type` is also its own type. Types are first-class values, so a procedure can take one as an argument, and an array can hold types as its elements. A type such as `s32` may be stored in a variable.[1][2][3][4]

A value's type fixes both its representation and the operations that may be applied to it. The language is statically typed, and the compiler fixes the type of each constant, variable and expression during compilation. Every type is determined at compile time, and type decisions are made then rather than at runtime. Code that runs at compile time can compute a type, and a variable declaration can then use that type.[5][6][7][8][9]

Types can be used both during compilation and at runtime, and while the program runs, a type value is stored as an integer that names one of the compiler's types. The language never creates types at runtime, but user code can build a pointer to type information and fill it in, even when that pointer corresponds to no type the program knows.[10][11][12][13][14]

## Type declarations

A type is declared by placing `::` between the name and its definition. The type position of a declaration is expected to hold a constant type.[15][16]

```jai
Pid :: u32;
```

A declaration whose right-hand side is `int` binds its name to a type value, because `int` is itself of type `Type`. Struct types are introduced by the keyword `struct`, and their members sit between braces. A variable whose initial value is a struct instance takes that struct as its type.[17][18][19]

```jai
Lily_Move_Info :: struct {
    lily: *Lily;
    target_position: Vector3;
}
```

## Anonymous types

Any type can be anonymous. Type lists are a native structure and need no variadics. Struct and enum types that are anonymous can be handed around as type values.[20][21][2]

## Type identity

Type checking compares the types themselves, not their names. The language does not rely on nominal typing, so types that share a name are not automatically compatible. Aliases that name the same underlying type are not separate types when type checking. The language also has no type classes.[22][23][24][25]

## Type expressions

The compiler can tell from where an expression appears whether it denotes a type, even though that type's definition comes later in compilation. Each type is a symbol that the parser treats as an expression. Writing `#type` before a procedure type marks the expression as a type rather than a function pointer.[26][27][28]

## Built-in types

Structs are not the only kind of type, since integers, floating-point numbers, procedures, arrays and pointers are types too. The operand of `size_of` is a type, which avoids ambiguity.[29][30] `size_of(x)` of a variable is an error.

## Integer types

The name `int` is an alias for `S64`. Integer types widen automatically. Integers of different types may be combined in one expression, and an integer combined with a floating-point value is converted to the floating-point type.[31][32][33]

### Signedness

The compiler applies strict checks to mismatched signedness in subtraction. Values of an unsigned type are never below zero.[34][35]

## Literals and floating-point constants

A literal that is not constant may appear only inside imperative scope. A float constant takes no `F` suffix.[36][37]

## Overflow

Arithmetic overflow checks are off unless a build turns them on, and a result that does not fit then wraps. Some integer operations wrap by definition of the language, so wrapping is a defined result rather than undefined behavior.[38][39]

## Booleans

The compiler rejects `signed` combined with type `bool`. The integer literal `0` cannot initialize a `bool` directly.[40][41]

```jai
value : bool = 0;
```

Negation turns `true` into `false` and `false` into `true`. A boolean AND is true exactly when both of its operands are true. A boolean OR is false exactly when both of its operands are false. Adding a Boolean to an integer is rejected, because the language is strongly typed.[42][43][44][45]

## The `Any` type

The `Any` type holds values whose type cannot be fixed beforehand, and it is handled at runtime. The same `Any` can contain a string or a value of another type.[46][47]

Internally an `Any` value is a two-member struct: its first member points to type information, and its second member is a void pointer to the value. Its type is reachable as `Any.type`, and the value's address as `Any.value`. Runtime type information is kept in one of these fields.[48][49][50]

A value converted implicitly to `Any` yields two pointers: one to its type data and one to the value itself. Passing an argument of type `Any` does not make the procedure polymorphic. The compiler performs this implicit conversion for any value.[51][52] An `Any` made from a variable, a member, an array element or a dereferenced pointer points at it, so writing through the `Any` changes it, whatever the other arguments of the call do; any other value is pointed at in a temporary. A parameter of another type still takes the value the variable had before the calls in the arguments after it ran.

## Distinct types

A distinct type declared over `u32` is not implicitly converted to or from `u32`, but numeric literals convert implicitly to it.[53]

```jai
Handle :: #type, distinct u32;
a: Handle = 5;
```

Values that are not literals never convert implicitly to `Handle`, so `cast` must be used. Applying `cast` to a string literal yields a value of the named distinct type. Built-in arithmetic operators accept a distinct integer together with integer literals, without a cast.[53][54]

## isa types

A type declared as `isa Filename` implicitly converts to `Filename`, and `Filename` implicitly converts to `string`. `Velocity3` and `Position3` each implicitly convert to `Vector3`, and neither implicitly converts to the other. Casting the integer `3` to `Fully_Pathed` does not yield a value of that type.[53][54]

## Type restrictions

If an argument's type differs from the one a restriction requires, the compiler can report an error. A variant currently cannot be used with a type restriction.[55][56]

## Optional access

The `optional` macro takes a member access chain. When a null pointer occurs anywhere along the chain, starting at the receiver, the result is a zeroed value whose type is that of the final member.[57]

```jai
optional(person.address.country.name)
```

`optional` takes an argument of kind `Code`, and its result has the type of that argument. The signature shows `$code` as a parameter of type `Code` and `code.type` as the return type.[57]

```jai
optional :: ($code: Code) -> code.type
```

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
[34]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line-twqxtf7vfzk 1:49:50
[35]: @jblow-stream-2025-03-28-late-night-overhead-map-club 1:05:00
[36]: @jblow-stream-2023-08-23-compiler-short-stream 0:18:17
[37]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 1:54:36
[38]: @jblow-stream-2023-09-16-nightpiler 1:31:03
[39]: @x-2023-08-26-1695482639350907300
[40]: @reddit-2024-02-20-can-booleans-be-declared-as-0-krc9zlx
[41]: @jblow-stream-2021-03-25-crank-session-lets-make-bytecode-debugger 2:22:47
[42]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:05:01
[43]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:05:11
[44]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:05:16
[45]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line 1:43:24
[46]: @jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info 0:24:54
[47]: @tsoding-daily-2026-06-11-stealing-ideas-from-nixos 0:10:22
[48]: @jblow-2015-02-12-demo-run-time-compile-time-type 0:12:34
[49]: @jblow-2015-05-08-replacing-printf-part-3 1:39:35
[50]: @tsoding-daily-2026-06-11-stealing-ideas-from-nixos 0:11:46
[51]: @jblow-2015-02-12-demo-run-time-compile-time-type 0:12:48
[52]: @jblow-2017-07-23-demo-implicit-polymorphism-stronger-type-info 0:20:49
[53]: @jblow-stream-2021-11-27-blast-processing 1:40:42
[54]: @jblow-stream-2021-11-27-blast-processing 0:02:02
[55]: @jblow-2016-03-17-demo-structs-parameters 0:09:26
[56]: @jblow-stream-2021-11-27-blast-processing 1:24:26
[57]: @reddit-2026-07-20-optional-chaining-jai-1v1ljmd
