# Polymorphic types and variables

Polymorphic type parameters, `$` variables, autopoly and size polymorphism.

## Polymorph variables

A name prefixed by `$` introduces a polymorph variable, and the `$` marker is accepted only in a procedure or struct header. An inner procedure may return a polymorph variable that belongs to an outer procedure.[1][2][3]

## Type variables

`$T` introduces a polymorphic type parameter, and the plain name `T` refers to it. A parameter whose type is written with `$` is a type variable, and the type it takes is fixed when the procedure is called. A `$T` type parameter takes its type from the argument where `$T` is written, and that type is used to check the other parameters and the return type. The declaration below places `$T` on `p`, which determines the type checked for `q` and the return type.[4][5][6][7]

```jai
add :: (p: $T, q: T) -> T { return p + q; }
```

## Type restrictions

A `$T/Base` restriction requires the matched struct to be related to the struct `Base`.[8][9]

## Polymorphic types

Only structs and procedures can be polymorphic. A procedure call can instantiate a polymorphic type, and its polymorphic variables may be supplied in varying orders. Calling a procedure with concrete type arguments makes the polymorphic type it uses more specific.[10][11][12]

### Matching and type checking

Matching a procedure that has polymorphic variables follows the regular type-matching rules. Array dimensions take part in the matching of polymorph variables. During type checking, a polymorphic value receives a special type that marks its type as unknown. When polymorphic variables in a signature are solved, constants may be baked into the resulting procedure.[13][14][15][16]

## Autopoly

With autopoly, a parameter is declared with the name of a polymorphic struct and no arguments, and each call takes the arguments from the value passed, with no extra declaration by the programmer. A parameter whose struct has default arguments is auto-polymorphized like any other, so it accepts an instance with other arguments.[17][18][19][20]

## Errors

Referring to a polymorph variable outside a procedure is an error. Illegal polymorph variable declarations are errors, whether they come from parsing or are added to a syntax tree directly. Storing polymorphic values in global data is an error. Matching against `$T/interface Poly` is an error when `Poly` is a polymorphic type.[21][22][23][24]

[1]: @jblow-stream-2020-06-22-morning-compiler-improvement 1:09:07
[2]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-7 1:56:24
[3]: @jblow-stream-2019-09-04-compiler-cleanup-patrol 1:12:48
[4]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38mp3
[5]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:03:48
[6]: @judah-2024-04-22-jai-w-judah-003-modify 0:11:07
[7]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:06:03
[8]: @jblow-stream-2020-12-03-programming-3 2:54:04
[9]: @jblow-stream-2026-02-07-slow-day-lets-get-it-done 0:11:41
[10]: @jblow-2018-05-29-wrong-turn-part-2 0:14:34
[11]: @jblow-stream-2019-01-29-compiler-profilin 0:38:00
[12]: @jblow-2018-05-27-compiler-refactoring-removing-bad-thing-about 0:06:11
[13]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 0:43:00
[14]: @jblow-stream-2021-06-06-editing-text-files 1:22:45
[15]: @jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup 0:17:24
[16]: @jblow-clips-2024-07-25-jonathan-blow-design-jai 0:12:52
[17]: @jblow-2018-05-29-wrong-turn-part-1 1:57:05
[18]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 2:12:08
[19]: @jblow-stream-2020-01-08-programming-compiler-stuff 3:15:46
[20]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 0:49:43
[21]: @jblow-stream-2021-06-07-editing-text-files-2 0:11:12
[22]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 0:47:35
[23]: @jblow-stream-2021-03-22-compiler-fixins 5:01:29
[24]: @jblow-stream-2021-12-19-delivering-value-people-short-stream 0:57:19
