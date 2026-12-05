# Polymorphic parameters

`$` parameters, polymorphic arguments and return types of polymorphic procedures.

## The `$` marker

In a type position, `$` declares a polymorphic type parameter, and in a value position it marks an argument that can be baked at compile time. [@judah-2024-04-22-jai-w-judah-003-modify, 0:18:37]

A `$` may appear in either a type or a value position only inside a parameter list. [@judah-2024-04-22-jai-w-judah-003-modify, 0:20:42]

An argument whose name is preceded by `$` must be a value the compiler knows at compile time and can bake. [@judah-2024-04-22-jai-w-judah-003-modify, 0:17:59]

A `$` in front of a value makes that value constant within the compile-time scope. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:28:04]

A `$` placed in front of a procedure name causes a baked version to be generated for whatever argument value is passed in. [@jblow-2018-06-06-q-after-compiler-demo-small-features, 0:03:17]

## Polymorphic parameters

### Declaration and types

A polymorphic parameter is introduced with `$` ahead of its type, as in the declaration below. [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu, 2:06:34]

```
find_or_create_state :: (table: $T/Table, hash: u64) -> *T.Value_Type {
```

A polymorphic parameter has no fixed type. [@jblow-stream-2019-01-29-happy-fun-compiler-bug-time, 1:30:00]

A procedure parameter may have a variable in its type position, written `X: $T`. [@jblow-stream-2021-12-10-documenting-continued, 1:52:28]

A template type variable, for example `C`, may be read as an ordinary variable inside the procedure body. [@jblow-2016-09-01-demo-quick-lambdas-looping-polymorph-solver, 0:39:53]

A procedure header may refer to the `type_info` of a polymorphic argument. [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him, 2:05:25]

The `$` type parameter has to be resolved during compilation before any value of that type can be created. [@jblow-stream-2021-07-21-discussion-about-notes, 0:51:51]

A `$` on the type of a struct parameter adds nothing, because such parameters are known at compile time, so it may be left out. [@jblow-stream-2021-12-10-documenting-continued, 0:38:10]

If a parameter has an auto poly type, the compiler stores the type of the matched argument in its list of target types for later use. [@jblow-stream-2022-01-06-nose-grindstone-ow, 0:10:51]

A procedure argument declared with slash notation accepts a struct that has a matching embedded struct, and the caller need not cast down to the embedded one. [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:19:29]

### Signatures

Every variable in a polymorphic procedure's signature must be computable in a single step, and signature forms that break this rule are illegal. [@jblow-stream-2021-11-24-delivering-value-people-by-shipping-0, 0:21:47]

## Baking

Parameters marked with `$` are baked at compile time, and the compiler may optimize the procedure using their compile-time values. [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 3:18:50] [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 3:18:55]

A polymorphic procedure is compiled again for each value of its `$` parameter, and each result is a distinct struct. [@jblow-stream-2024-10-04-delivering-value-people, 0:33:49]

The `$$` notation bakes an argument when that argument is constant. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages, 2:32:52]

Even when it is mandatory, a `$x: bool` parameter is treated as an argument during baking. [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 1:32:52]

Baking can remove a polymorphic parameter entirely, so the compiled runtime procedure takes no parameter for that argument. [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:55:30]

In the declaration below, the `$IS_SIN` parameter is compile-time constant. [@jblow-stream-2020-12-04-compiler-lets-do-math-functions-then, 4:32:39]

```
sin_or_cos :: (x: float64, $IS_SIN: bool) -> float64 (
```

A baked numeric parameter may keep an indeterminate size and signedness if the compiler has left those properties unresolved. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 1:09:12]

## Overload selection

### Checking arguments

When testing whether an overload can be called, the compiler first duplicates its polymorphic arguments, then instantiates their constants blocks, and only afterwards matches types. [@jblow-2018-05-29-wrong-turn-part-1, 0:19:41]

When an argument is supplied to a procedure, the compiler checks whether it is a polymorphic procedure and, if so, places its identifiers into the constants block. [@jblow-2018-05-29-wrong-turn-part-1, 1:37:00]

Whether an argument is polymorphic can be determined only at inference time. [@jblow-2018-05-29-robustness-advanced-polymorphism-cases, 1:35:13]

Once an overload has been picked, polymorphic arguments are checked, which allows metaprograms to find the proper overload. [@jblow-stream-2021-11-01-compilers-can-compile-programs, 2:37:36]

### Argument compilation

A polymorphic argument is compiled separately for each call, using the type that call supplies. [@jblow-2017-07-10-constructors-destructors, 0:25:51]

Polymorphic arguments are reduced to literals only after the arguments are ordered by value. [@jblow-2017-10-05-compiler-debugging-2, 0:09:36]

When one procedure takes another as an argument, polymorphic variables of that inner procedure are carried up to the outermost procedure, a behaviour called stealing. [@jblow-stream-2019-01-29-robustness-weird-polymorphism-cases, 1:12:26]

For a polymorphic procedure, a compile-time metaprogram can read the types of resolved arguments while the remaining argument or return types stay unknown. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 2:42:24]

The compiler relies on the `Verargs` argument when it solves for polymorphic variables. [@jblow-2018-02-09-better-procedure-calls-1, 0:18:58]

### Headers and bodies

When a polymorph header is generated, pattern matching checks only the polymorphic arguments, so a generated header may accept a call where the polymorphic arguments line up but the non-polymorphic ones do not. [@jblow-stream-2020-12-03-night-time-compiler-bug-fix, 0:29:12] [@jblow-stream-2020-12-03-night-time-compiler-bug-fix, 0:29:39]

A compiler flag stops the body of a polymorph procedure from being compiled once the header has been produced. [@jblow-stream-2020-12-03-night-time-compiler-bug-fix, 0:28:43]

## Return types

When a procedure's polymorphic variable occurs only in the return type and the call has no arguments, the compiler receives nothing that determines the return type. [@jblow-2017-06-26-compiler-programming-polymorphism-cleanup-4, 0:02:56]

Calling such a function directly is invalid unless the type is given explicitly or the function supplies a default through `modify`. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:37:52]

A procedure whose return value is polymorphic may accept no parameters and produce a type. [@jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup-zpi7chlcigk, 0:06:52]

Selection among polymorphic procedures can depend on the type a call is expected to return. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:36:35]

## Literal arguments

A literal passed to a polymorphic variable must carry an explicit type when the check runs before the `#modify` block. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:26:03]

## Errors

A call to a polymorphic procedure that expects arguments but receives none is reported by the compiler as an error. [@jblow-2018-02-09-better-procedure-calls-1, 0:22:30]

Rather than type-checking a polymorphic argument at the call, the compiler may fail and report the problem in the body of the procedure. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 1:11:41]

Passing `null` as a polymorphic argument makes the compiler report an error rather than crash or miscompile. [@jblow-stream-2022-01-01-making-value-people, 3:10:40]
