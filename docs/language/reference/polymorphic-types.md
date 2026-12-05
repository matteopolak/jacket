# Polymorphic types and variables

Polymorphic type parameters, `$` variables, autopoly and size polymorphism.

## Polymorph variables

A name prefixed by `$` introduces a polymorph variable. [@jblow-stream-2020-06-22-morning-compiler-improvement, 1:09:07] The `$` marker is accepted only inside a procedure's argument list. [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:56:24] A polymorph variable is stored in a types scope that sits one scope above the procedure's arguments and before the procedure's parent scope. [@jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup, 0:57:20]

An inner procedure may return a polymorph variable that belongs to an outer procedure. [@jblow-stream-2019-09-04-compiler-cleanup-patrol, 1:12:48]

## Type variables

`$T` both introduces and refers to a polymorphic parameter. [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38mp3] A parameter whose type is written with `$` is a type variable, and the type it takes is fixed when the procedure is called. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:03:48]

A `$t` type parameter takes its type from the argument where `$t` first appears in the parameter list, and that type is used to check the other parameters and the return type. [@judah-2024-04-22-jai-w-judah-003-modify, 0:11:07] [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:06:03]

The declaration below places `$T` on `p`, which determines the type checked for `q` and the return type. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:06:03] [@judah-2024-04-22-jai-w-judah-003-modify, 0:11:07]

```jai
add :: (p: $T, q: T) -> T
```

## Type restrictions

A `$T/substruct` constraint requires the matched struct to relate to the struct that `T` represents. [@jblow-stream-2020-12-03-programming-3, 2:54:04] Type restrictions are checked while a polymorphic procedure is processed. [@jblow-stream-2026-02-07-slow-day-lets-get-it-done, 0:11:41]

## Polymorphic types

A type definition that carries the polymorphic flag counts as polymorphic. [@jblow-stream-2020-07-23-compiler-pro-gramming-code-deletion-party, 2:30:54] Polymorphism applies only to structs and procedures. [@jblow-2018-05-29-wrong-turn-part-2, 0:14:34]

A procedure call can instantiate a polymorphic type, and its polymorphic variables may be supplied in varying orders. [@jblow-stream-2019-01-29-compiler-profilin, 0:38:00] Calling a procedure with concrete type arguments makes the polymorphic type it uses more specific. [@jblow-2018-05-27-compiler-refactoring-removing-bad-thing-about, 0:06:11]

A pointer cannot refer to polymorphic data. [@jblow-stream-2019-01-29-big-structural-change-again-compiler-uh, 2:09:56] Matching a procedure that has polymorphic variables follows the regular type-matching rules. [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 0:43:00] Array dimensions take part in the matching of polymorph variables. [@jblow-stream-2021-06-06-editing-text-files, 1:22:45]

During type checking, a polymorphic value receives a special type that marks its type as unknown. [@jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup, 0:17:24] When polymorphic variables in a signature are solved, constants may be baked into the resulting procedure. [@jblow-clips-2024-07-25-jonathan-blow-design-jai, 0:12:52]

## Autopoly

With autopoly, a polymorphic struct is passed as if it were an ordinary struct, and the compiler supplies its polymorphic arguments. [@jblow-2018-05-29-wrong-turn-part-1, 1:57:05] Autopoly structs are instantiated without a declaration written by the programmer. [@jblow-stream-2019-01-29-big-structural-change-again-compiler-uh, 2:12:08]

A polymorphic procedure that takes an auto-poly declaration is called in the same way as a procedure whose struct takes polymorphic parameters. [@jblow-stream-2020-01-08-programming-compiler-stuff, 3:15:46] A parameter whose struct has default arguments is not auto-polymorphized. [@jblow-stream-2019-01-29-robustness-weird-polymorphism-cases, 0:49:43]

A struct being polymorphed has its member types treated as available, provided its parameters and its polymorphic definition are both known. [@jblow-2018-05-27-compiler-debugging-experimenting-eye-tracker, 0:14:17]

## Inline assembly

In inline assembly, a `?bits` suffix on a mnemonic makes its operand size count in bits. [@valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part, 1:46:39]

## Errors

Referring to a polymorph variable outside a procedure is an error. [@jblow-stream-2021-06-07-editing-text-files-2, 0:11:12] Illegal polymorph variable declarations are errors, whether they come from parsing or are added to a syntax tree directly. [@jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup, 0:47:35] Storing polymorphic values in global data is an error. [@jblow-stream-2021-03-22-compiler-fixins, 5:01:29] Matching against `$T/interface Poly` is an error when `Poly` is a polymorphic type. [@jblow-stream-2021-12-19-delivering-value-people-short-stream, 0:57:19]
