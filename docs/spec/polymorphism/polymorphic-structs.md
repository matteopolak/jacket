# Polymorphic structs

A struct can take parameters, and each set of arguments yields its own struct type.

## Declaration

A struct may declare parameters, as a procedure does, and it is not a concrete type until they are supplied. The parameter list has the same shape as a procedure's, and it declares parameters for the struct without making the struct a procedure. A parameter is written with `$` as it is for procedures, and its type may itself hold a `$` variable.[1][2][3][4][5][6][7][8][9][10][11]

```jai
Tagged_Union :: struct (fields: .. Tag_To_Type($T)) {
    // ...
}
```

## Meaning and constants block

At compile time, a polymorphic struct works like a procedure: it receives type arguments and yields a new type. It has a constants block that holds its arguments, and the body of the struct is in its own scope, nested inside the constants block.[12][13][14]

## Parameters

Parameters of a polymorphic struct can be values, not only types, of any kind, and a pointer type can be passed as a type argument without the `type` keyword. Each parameter is a compile-time constant, fixed once its type is instantiated, so its arguments have to be known at compile time and the parameter needs no `$`.[15][16][17][18][19][20][21][22][23][24][25][26][27][28] A parameter's type may be a type parameter declared after it, as in `struct($T: Type, $N: I, $I: Type = u32)`.[29]

The body of a struct may refer to its arguments and use them to set the types and values of its members, so an array length in it may depend on a parameter. Inside a polymorphic struct, `#this` is a compile-time constant that stands for the enclosing struct type, though a struct's arguments may not refer to `#this`, because that would be circular. Adding polymorphic arguments with default values to a struct that was not polymorphic can leave procedures that take that struct compiling unchanged.[30][31][32][20][21][22][23][24][25][26][27][28]

A procedure argument may be a pointer to a struct whose size is not yet known. Overloads of parameterized types are unsupported, and declaring one is an error.[20][21][22][23][24][25][26][27][28]

## Parameter defaults

A struct parameter can have a default. An argument given at instantiation replaces it, and otherwise the parameter takes the default, which may be a constant struct literal.[33][34][35][36][37] Here one value is created with an explicit argument and one with none.

```jai
p1: Has_One_Default_One_Param(5);
p2: Has_One_Default_One_Param;
```

## Instantiation

A polymorphic struct is instantiated with the same syntax as a procedure call, which yields a specialized copy of the struct. Instantiation must supply every parameter that has no default, and leaving one out is an error. When the arguments match an earlier instantiation, the existing struct is returned.[38][39][40][41][42]

## Incomplete structs

A polymorphic struct cannot serve as a runtime value until every parameter is specified, and executable code cannot dereference it before then. While some of its parameters remain unfixed, it has no known size in memory.[43][44][45][46][47][48]

Code inside a struct body that relies on a polymorphic type parameter is not run until the type becomes known, and the field types are determined once the arguments are supplied.[49][50][51]

## Procedure headers

In a procedure header, a polymorphic struct type that omits its parameters matches arguments carrying any values for them, so a procedure may take any instantiation of a polymorphic struct and work on its values generically. Such a type is shorthand for spelling out its type parameters.[52][53][54]

## Non-polymorphic structs

A struct with no parameters may still contain a constant procedure member that is polymorphic, but the compiler rejects one that has a polymorphic data member.[55][56]

## Errors

When a struct parameter expects a constant type and receives something else, the compiler reports an error. The compiler also detects infinite recursion among struct polymorphs.[57][58]

[1]: @jblow-2018-05-27-compiler-refactoring-removing-bad-thing-about 0:06:19
[2]: @jblow-2017-10-05-compiler-debugging-2 0:06:48
[3]: @jblow-stream-2021-03-21-morning-compiler-programming 1:12:02
[4]: @jblow-stream-2021-12-10-documenting-continued 0:21:37
[5]: @jblow-stream-2021-12-10-documenting-continued 1:47:40
[6]: @jblow-stream-2025-05-03-gaming-now-compiler-later 5:59:45
[7]: @jblow-2016-03-17-demo-structs-parameters 0:02:50
[8]: @jblow-2020-03-30-discussion-making-programming-language-parsers 0:29:34
[9]: @jblow-stream-2021-03-21-morning-compiler-programming 4:20:16
[10]: @jblow-2017-05-27-q-switch-location 0:16:20
[11]: @episode-7-unions-2026-11-24-learning-jai-programming 0:18:42
[12]: @jblow-stream-2019-01-29-compiler-programming-4 0:12:31
[13]: @jblow-stream-2021-06-07-editing-text-files-2 0:14:33
[14]: @tsoding-daily-2022-06-27-custom-hot-reloading-jai 1:00:44
[15]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 4:25:04
[16]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 0:48:33
[17]: @jblow-stream-2021-12-10-documenting-continued 1:51:55
[18]: @jblow-stream-2021-12-10-documenting-continued 0:22:23
[19]: @jblow-stream-2021-12-10-documenting-continued 1:53:08
[20]: @jblow-2016-03-17-demo-structs-parameters 0:03:26
[21]: @jblow-stream-2021-12-10-documenting-continued 0:38:01
[22]: @jblow-2016-03-17-demo-structs-parameters 0:03:19
[23]: @jblow-stream-2020-06-22-programming-discussion-making-programming 1:10:08
[24]: @jblow-stream-2019-09-04-working-that-compiler-stuff-2 0:31:41
[25]: @jblow-2015-08-05-demo-bounds-check-here-strings-overloading 1:08:05
[26]: @jblow-stream-2019-09-04-learning-design-patterns-webscale-big-data 3:22:40
[27]: @jblow-2018-05-27-compiler-debugging-experimenting-eye-tracker 0:26:32
[28]: @jblow-stream-2022-03-15-delivering-value-people 1:12:54
[29]: @shadowcurse/tempest src/fixed_array.jai:1
[30]: @jblow-stream-2021-12-10-documenting-continued 0:22:49
[31]: @jblow-stream-2021-11-28-delivering-bitter-herb-people 0:40:10
[32]: @jblow-stream-2020-06-22-programming-compiler-stuff 2:01:50
[33]: @tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai 1:30:52
[34]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 2:58:59
[35]: @jblow-stream-2019-01-29-game-engine-programming-particles 0:34:16
[36]: @jblow-2018-09-23-game-engine-programming-particle-system-features 0:29:41
[37]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 2:58:31
[38]: @jblow-stream-2020-06-22-programming-compiler-stuff 2:04:00
[39]: @jblow-stream-2019-01-29-compiler-debugging-time 0:07:44
[40]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 2:21:23
[41]: @jblow-stream-2021-12-10-documenting-continued 0:46:33
[42]: @jblow-stream-2019-01-29-compiler-programming-4 1:16:53
[43]: @jblow-stream-2021-12-10-documenting-continued 0:40:29
[44]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 2:09:36
[45]: @jblow-stream-2021-03-21-morning-compiler-programming 1:12:58
[46]: @jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu 2:06:29
[47]: @jblow-stream-2019-01-29-compiler-programming-4 0:15:54
[48]: @jblow-2017-10-05-compiler-debugging-3 0:30:09
[49]: @jblow-stream-2021-06-18-bugsnax-involving-polymorphic-structs 1:10:36
[50]: @jblow-stream-2020-06-22-programming-compiler-stuff 2:00:41
[51]: @jblow-stream-2021-03-21-morning-compiler-programming 2:28:16
[52]: @jblow-stream-2021-12-10-documenting-continued 1:29:00
[53]: @jblow-stream-2021-12-10-documenting-continued 1:22:13
[54]: @jblow-2018-05-29-wrong-turn-part-1 0:16:09
[55]: @jblow-stream-2019-09-04-learning-adts-clojure-transpiled-wasm-aws 1:45:45
[56]: @jblow-stream-2021-11-01-compilers-can-compile-programs 0:50:40
[57]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 4:25:22
[58]: @jblow-stream-2021-06-24-bugsnax-little-old-place-where 4:36:26
