# Polymorphic structs

Structs with `$` parameters and how they are instantiated.

## Declaration

A struct may declare parameters, and it is not usable as a concrete type until they are supplied, though it may still be specialized further. A struct declaration can have an argument list, as a procedure declaration can. A polymorphic argument is written with `$` in front of its type parameter, as it is for procedures. A struct parameter may use `$T` as its polymorphic type, as in the declaration below.[1][2][3][4][5][6]

```jai
Tagged_Union :: struct (fields: .. Tag_To_Type($T))
```

## Meaning and constants block

At compile time, a polymorphic struct works like a function: it receives type arguments and yields a new type. A polymorphic struct has a constants block that holds its arguments. The body of the struct is in its own scope, which is nested inside the constants block.[7][8][9]

## Parameters

Parameters of a polymorphic struct can be values, not only types. A pointer type can be passed as a type argument without the `type` keyword. Each parameter of a struct is a compile-time constant, fixed once its type is instantiated, and its arguments have to be known at compile time.[10][11][12][13][14] A parameter's type may be a type parameter declared after it, as in `struct($T: Type, $N: I, $I: Type = u32)`.[15]

The body of a struct may refer to its arguments and use them to set the types and values of its members. Inside a polymorphic struct, `this` is a compile-time constant that stands for the enclosing struct type. Adding polymorphic arguments with default values to a struct that was not polymorphic can leave procedures that take that struct compiling unchanged.[16][17][18]

## Instantiation

A polymorphic struct is instantiated with the same call syntax as a procedure call. Instantiating a polymorphic struct yields a copy of the struct, and its body is copied when it is specialized. Instantiation must supply every parameter, and leaving one out is an error. When the arguments match an earlier instantiation, the existing struct is returned.[19][20][21][22][23]

## Incomplete structs

### Runtime use

A polymorphic struct cannot serve as a runtime value until every parameter is specified, and at runtime it cannot be made concrete unless the missing parameters are supplied. Executable code cannot dereference a polymorphic struct until every parameter is supplied and the struct is concrete.[24][25][26][27]

A void pointer does not supply the information needed to identify the parameters of a polymorphic struct. Code inside a struct body which relies on a polymorphic type parameter is not run until the type becomes known. The print facility cannot print polymorphic structs.[28][29][30]

### Size

While some of its parameters remain unfixed, a polymorphic struct has no known size in memory. A polymorphic struct cannot be sized before its arguments have known sizes.[31][32]

### Fields

The field types of a polymorphic struct are determined once its arguments are supplied. Each polymorphic member of such a struct has to be determined by the arguments or by some other source.[33][34]

## Procedure headers

In a procedure header, a polymorphic struct type that omits its parameters matches arguments carrying any values for them. A procedure may take any instantiation of a polymorphic struct and work on its values generically. In a header, the compiler implicitly converts a polymorphic struct type as shorthand for spelling out its type parameters.[35][36][37]

Struct polymorphs accept varargs, whereas procedure polymorphs do not. Matching a polymorphic struct does not cover a polymorphic procedure passed into another polymorphic procedure, whereas function matching does.[38][39]

## Non-polymorphic structs

A struct with no parameters may still contain a constant procedure member that is polymorphic. A struct with no parameters is rejected by the compiler when it has a polymorphic data member. A struct with no parameters cannot hold a lambda whose type depends on the size of its captures.[40][41][42]

## Errors

When a struct parameter expects a constant type and receives something else, the compiler reports an error. The compiler detects infinite recursion among struct polymorphs.[43][44]

[1]: @jblow-2018-05-27-compiler-refactoring-removing-bad-thing-about 0:06:19
[2]: @jblow-2017-10-05-compiler-debugging-2 0:06:48
[3]: @jblow-stream-2021-03-21-morning-compiler-programming 1:12:02
[4]: @jblow-stream-2021-12-10-documenting-continued 0:21:37
[5]: @jblow-stream-2021-12-10-documenting-continued 1:47:40
[6]: @jblow-stream-2025-05-03-gaming-now-compiler-later 5:59:45
[7]: @jblow-stream-2019-01-29-compiler-programming-4 0:12:31
[8]: @jblow-stream-2021-06-07-editing-text-files-2 0:14:33
[9]: @tsoding-daily-2022-06-27-custom-hot-reloading-jai 1:00:44
[10]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 4:25:04
[11]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 0:48:33
[12]: @jblow-stream-2021-12-10-documenting-continued 1:51:55
[13]: @jblow-stream-2021-12-10-documenting-continued 0:22:23
[14]: @jblow-stream-2021-12-10-documenting-continued 1:53:08
[15]: @shadowcurse/tempest src/fixed_array.jai:1
[16]: @jblow-stream-2021-12-10-documenting-continued 0:22:49
[17]: @jblow-stream-2021-11-28-delivering-bitter-herb-people 0:40:10
[18]: @jblow-stream-2020-06-22-programming-compiler-stuff 2:01:50
[19]: @jblow-stream-2020-06-22-programming-compiler-stuff 2:04:00
[20]: @jblow-stream-2019-01-29-compiler-debugging-time 0:07:44
[21]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 2:21:23
[22]: @jblow-stream-2021-12-10-documenting-continued 0:46:33
[23]: @jblow-stream-2019-01-29-compiler-programming-4 1:16:53
[24]: @jblow-stream-2021-12-10-documenting-continued 0:40:29
[25]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 2:09:36
[26]: @jblow-stream-2021-03-21-morning-compiler-programming 1:12:58
[27]: @jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu 2:06:29
[28]: @jblow-stream-2021-11-01-compilers-can-compile-programs 0:33:08
[29]: @jblow-stream-2021-06-18-bugsnax-involving-polymorphic-structs 1:10:36
[30]: @jblow-2019-11-02-implementing-user-level-soa-functionality-part 0:14:34
[31]: @jblow-stream-2019-01-29-compiler-programming-4 0:15:54
[32]: @jblow-2017-10-05-compiler-debugging-3 0:30:09
[33]: @jblow-stream-2020-06-22-programming-compiler-stuff 2:00:41
[34]: @jblow-stream-2021-03-21-morning-compiler-programming 2:28:16
[35]: @jblow-stream-2021-12-10-documenting-continued 1:29:00
[36]: @jblow-stream-2021-12-10-documenting-continued 1:22:13
[37]: @jblow-2018-05-29-wrong-turn-part-1 0:16:09
[38]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 3:21:43
[39]: @jblow-stream-2021-06-07-editing-text-files-2 0:55:43
[40]: @jblow-stream-2019-09-04-learning-adts-clojure-transpiled-wasm-aws 1:45:45
[41]: @jblow-stream-2021-11-01-compilers-can-compile-programs 0:50:40
[42]: @x-2020-03-04-1235291894130905088
[43]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 4:25:22
[44]: @jblow-stream-2021-06-24-bugsnax-little-old-place-where 4:36:26
