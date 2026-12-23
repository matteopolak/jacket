# Polymorphic types and variables

Polymorphic type parameters, `$` variables, autopoly and size polymorphism.

## Polymorph variables

A name prefixed by `$` introduces a polymorph variable, and the `$` marker is accepted only inside a procedure's argument list. A polymorph variable is stored in a types scope that sits one scope above the procedure's arguments and before the procedure's parent scope. An inner procedure may return a polymorph variable that belongs to an outer procedure.[1][2][3][4]

## Type variables

`$T` both introduces and refers to a polymorphic parameter. A parameter whose type is written with `$` is a type variable, and the type it takes is fixed when the procedure is called. A `$t` type parameter takes its type from the argument where `$t` first appears in the parameter list, and that type is used to check the other parameters and the return type. The declaration below places `$T` on `p`, which determines the type checked for `q` and the return type.[5][6][7][8]

```jai
add :: (p: $T, q: T) -> T
```

## Type restrictions

A `$T/substruct` constraint requires the matched struct to relate to the struct that `T` represents. Type restrictions are checked while a polymorphic procedure is processed.[9][10]

## Polymorphic types

A type definition that carries the polymorphic flag counts as polymorphic. Polymorphism applies only to structs and procedures. A procedure call can instantiate a polymorphic type, and its polymorphic variables may be supplied in varying orders. Calling a procedure with concrete type arguments makes the polymorphic type it uses more specific. A pointer cannot refer to polymorphic data.[11][12][13][14][15]

### Matching and type checking

Matching a procedure that has polymorphic variables follows the regular type-matching rules. Array dimensions take part in the matching of polymorph variables. During type checking, a polymorphic value receives a special type that marks its type as unknown. When polymorphic variables in a signature are solved, constants may be baked into the resulting procedure.[16][17][18][19]

## Autopoly

With autopoly, a polymorphic struct is passed as if it were an ordinary struct, and the compiler supplies its polymorphic arguments. Autopoly structs are instantiated without a declaration written by the programmer. A polymorphic procedure that takes an auto-poly declaration is called in the same way as a procedure whose struct takes polymorphic parameters. A parameter whose struct has default arguments is auto-polymorphized like any other, so it accepts an instance with other arguments. A struct being polymorphed has its member types treated as available, provided its parameters and its polymorphic definition are both known.[20][21][22][23][24]

## Inline assembly

In inline assembly, a `?bits` suffix on a mnemonic makes its operand size count in bits.[25]

## Errors

Referring to a polymorph variable outside a procedure is an error. Illegal polymorph variable declarations are errors, whether they come from parsing or are added to a syntax tree directly. Storing polymorphic values in global data is an error. Matching against `$T/interface Poly` is an error when `Poly` is a polymorphic type.[26][27][28][29]

[1]: @jblow-stream-2020-06-22-morning-compiler-improvement 1:09:07
[2]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-7 1:56:24
[3]: @jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup 0:57:20
[4]: @jblow-stream-2019-09-04-compiler-cleanup-patrol 1:12:48
[5]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38mp3
[6]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:03:48
[7]: @judah-2024-04-22-jai-w-judah-003-modify 0:11:07
[8]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:06:03
[9]: @jblow-stream-2020-12-03-programming-3 2:54:04
[10]: @jblow-stream-2026-02-07-slow-day-lets-get-it-done 0:11:41
[11]: @jblow-stream-2020-07-23-compiler-pro-gramming-code-deletion-party 2:30:54
[12]: @jblow-2018-05-29-wrong-turn-part-2 0:14:34
[13]: @jblow-stream-2019-01-29-compiler-profilin 0:38:00
[14]: @jblow-2018-05-27-compiler-refactoring-removing-bad-thing-about 0:06:11
[15]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 2:09:56
[16]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 0:43:00
[17]: @jblow-stream-2021-06-06-editing-text-files 1:22:45
[18]: @jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup 0:17:24
[19]: @jblow-clips-2024-07-25-jonathan-blow-design-jai 0:12:52
[20]: @jblow-2018-05-29-wrong-turn-part-1 1:57:05
[21]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 2:12:08
[22]: @jblow-stream-2020-01-08-programming-compiler-stuff 3:15:46
[23]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 0:49:43
[24]: @jblow-2018-05-27-compiler-debugging-experimenting-eye-tracker 0:14:17
[25]: @valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part 1:46:39
[26]: @jblow-stream-2021-06-07-editing-text-files-2 0:11:12
[27]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 0:47:35
[28]: @jblow-stream-2021-03-22-compiler-fixins 5:01:29
[29]: @jblow-stream-2021-12-19-delivering-value-people-short-stream 0:57:19
