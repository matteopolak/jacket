# Polymorphic parameters

`$` parameters, polymorphic arguments and return types of polymorphic procedures.

## Compile-time parameters

A `$` before a parameter name makes that parameter compile-time: the procedure bakes it in at compile time, and inside the body its value is a constant within the compile-time scope. When the parameter is a type, that type must be resolved during compilation before a value of that type can be created. [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 3:18:50] [@jblow-stream-2021-07-21-discussion-about-notes, 0:51:51] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:28:04]

In a type position, `$` introduces a polymorphic type parameter. In a value position, `$` marks an argument that must be known at compile time and bakeable. For a procedure argument, the `$` form marks it as constant, which is used when polymorphic procedures are generated, and `$$` bakes an argument when it is constant. Dollar signs appear only in parameter lists. A `$` on the type of a struct parameter is redundant and can be left out, since such parameters are provided during compilation. [@judah-2024-04-22-jai-w-judah-003-modify, 0:18:37] [@judah-2024-04-22-jai-w-judah-003-modify, 0:17:59] [@judah-2024-04-22-jai-w-judah-003-modify, 0:20:42] [@valigo-2026-05-19-world-not-ready-jai, 0:13:59] [@jblow-stream-2019-10-01-compiler-programming-better-error-messages, 2:32:52] [@jblow-stream-2021-12-10-documenting-continued, 0:38:10]

Even though it is mandatory, a baked `$x: bool` parameter is treated as an argument. The `$IS_SIN` parameter is known during compilation in every case, so `static if` can select code based on its value. [@jblow-2018-06-06-q-after-compiler-demo-small-features, 0:20:10] [@jblow-stream-2020-12-04-compiler-lets-do-math-functions-then, 2:43:30] [@jblow-stream-2020-12-04-compiler-lets-do-math-functions-then, 4:32:39]

## Polymorphic type parameters

A parameter may declare a variable in its type position, as in `X: $T`. Each template type variable is also accessible as an ordinary variable inside the procedure. A polymorphic parameter has no fixed type. A polymorphic parameter may appear inside a parameterized type. [@jblow-stream-2021-12-10-documenting-continued, 1:52:28] [@jblow-stream-2025-05-03-gaming-now-compiler-later, 5:31:39] [@jblow-stream-2019-01-29-robustness-weird-polymorphism-cases, 0:09:39] [@jblow-2016-09-01-demo-quick-lambdas-looping-polymorph-solver, 0:39:53] [@jblow-stream-2019-01-29-happy-fun-compiler-bug-time, 1:30:00]

A parameter declared with slash notation accepts a struct that contains a compatible embedded struct, and the argument is not converted all the way down to that inner type. [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu, 2:06:34] [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:19:29]

```jai
find_or_create_state :: (table: $T/Table, hash: u64) -> *T.Value_Type {
```

## Instantiation

Each distinct value supplied for a `$` parameter causes the procedure to be recompiled, yielding its own instance. For each call, a polymorphic argument is compiled for the type that call uses. Writing `$` ahead of a procedure name causes an automatic baked version to be generated for the value of the argument that is passed. The compiler can optimize the procedure based on the values of its compile-time parameters. [@jblow-stream-2024-10-04-delivering-value-people, 0:33:49] [@jblow-2017-07-10-constructors-destructors, 0:25:51] [@jblow-2018-06-06-q-after-compiler-demo-small-features, 0:03:17] [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 3:18:55]

A baked polymorphic parameter is removed from the runtime procedure, which then takes no parameter for that argument. A baked numeric parameter can stay of indeterminate size and signedness until the compiler resolves those properties. [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:55:30] [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 1:09:12]

## Argument matching

A polymorphic argument is recognized as polymorphic only during inference. When an argument is supplied to a procedure, the compiler checks whether that argument is a polymorphic procedure and, if so, places its identifiers into the constants block. If a procedure receives a procedure that has polymorphic variables, those variables propagate outward to the top-level procedure, a behavior the language calls stealing. [@jblow-2018-05-29-robustness-advanced-polymorphism-cases, 1:35:13] [@jblow-2018-05-29-wrong-turn-part-1, 1:37:00] [@jblow-stream-2019-01-29-robustness-weird-polymorphism-cases, 1:12:26]

When the compiler tests whether an overload can be called, it duplicates the polymorphic arguments and instantiates their constant blocks ahead of type matching. Polymorphic arguments are checked after a matching overload has been chosen, so metaprograms can determine the correct overload. A metaprogram can receive some argument types of a polymorphic procedure while other types, whether argument or return types, are still unresolved. [@jblow-2018-05-29-wrong-turn-part-1, 0:19:41] [@jblow-stream-2021-11-01-compilers-can-compile-programs, 2:37:36] [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 2:42:24]

## Procedure headers

A polymorph header is generated by testing whether the polymorphic arguments pattern-match, and the non-polymorphic arguments are not tested. As a result, a generated header may accept polymorphic arguments that match the pattern while non-polymorphic arguments fail to match. A procedure header may use the `type_info` of a polymorphic argument. [@jblow-stream-2020-12-03-night-time-compiler-bug-fix, 0:29:12] [@jblow-stream-2020-12-03-night-time-compiler-bug-fix, 0:29:39] [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him, 2:05:25] [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-zv5ws7uzja, 0:01:04]

## Return types

Calling a polymorphic procedure directly is not possible when its type variable appears solely in the return type, unless the type is named explicitly or a default is given by `modify`. A procedure may have a polymorphic return value, accept no arguments, and return a type. The expected return type can determine which polymorphic procedure Jai selects. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:37:52] [@jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup-zpi7chlcigk, 0:06:52] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:36:35]

## Errors

If a literal is given to a polymorphic variable and is checked before the `#modify` block executes, it must carry an explicit type. Passing `null` as the value of a polymorphic procedure argument is reported by the compiler as an error rather than crashing or miscompiling. Calling a polymorphic procedure that needs arguments with none of them is reported by the compiler as an error. Every variable in a polymorphic procedure signature must be computable in a single step, so some forms of signature are not allowed. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:26:03] [@jblow-stream-2022-01-01-making-value-people, 3:10:40] [@jblow-2018-02-09-better-procedure-calls-1, 0:22:30] [@jblow-stream-2021-11-24-delivering-value-people-by-shipping-0, 0:21:47]
