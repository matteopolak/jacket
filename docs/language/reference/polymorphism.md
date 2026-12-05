# Polymorphic procedures

Polymorphic procedures: `$` parameters, polymorphic types and values, return types.

## Polymorphic procedures

A polymorphic procedure leaves some of its parameter or return types open until a call supplies them. [@jblow-stream-2021-11-30-documentapalooza-day-2, 0:36:47] [@jblow-stream-2021-11-30-documentapalooza-day-2, 0:20:23]

No runtime polymorphism exists, so the choice of types, and the specialization of a polymorphic procedure, happens entirely during compilation. [@jblow-clips-2024-07-25-jonathan-blow-design-jai, 0:11:41] [@jblow-stream-2020-01-08-evening-movement-debugging, 1:13:11]

## Declaration

### Parameters

A type parameter is introduced by writing `$` before its name. [@jblow-stream-2020-01-08-morning-movement-debugging, 0:13:55]

An array parameter may be written as `[]$T`. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0, 0:28:37]

```jai
array_contains :: inline (array: []$T, user_var: $12, $func: (*T, T2) ) ()
```

### Body and restrictions

Every polymorphic procedure needs a body, and type checking confirms that one is present. [@jblow-stream-2019-09-04-compiler-cleanup-patrol, 2:58:28] [@jblow-stream-2019-09-04-compiler-cleanup-patrol, 0:56:34]

A polymorphic procedure type may not be declared. [@jblow-stream-2019-01-29-big-structural-change-again-compiler-uh, 2:05:50]

A foreign procedure may not be polymorphic. [@jblow-2018-02-09-better-procedure-calls-1, 0:28:13]

The program entry point may not be polymorphic. [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 1:27:43]

## Constants and return types

Each polymorphic procedure has its own constants block, which is a scope placed above its arguments, returns and body. [@jblow-stream-2021-11-30-documentapalooza-day-2, 2:56:27] [@jblow-stream-2019-01-29-big-structural-change-again-compiler-uh, 0:12:44]

The `::` form in a constants block declares a type parameter that the returns block may use as a type, and its value is fixed at compile time. [@jblow-stream-2021-11-30-documentapalooza-day-2, 3:05:05]

The return type of a polymorphic procedure can be made to depend on parameter types by writing a trailing return type. [@reddit-2020-04-25-syntax-fokwat4]

An adaptable type may stand where a fixed type such as `int` could be written. [@jblow-stream-2021-11-30-documentapalooza-day-2, 0:37:11]

## Argument types

One argument may be fixed while the others stay polymorphic. [@jblow-2018-05-29-wrong-turn-part-1, 0:26:57]

Mixed numeric argument sizes are allowed as long as the smaller operand fits into the type of the larger one, and an operand that does not fit fails type checking. [@jblow-2019-04-07-compiler-programming-implementing-16-intrinsics, 2:30:50]

## Polymorphs and instances

A polymorph is a compile-time entity with no runtime value, and it is a semantic object rather than a macro expansion. [@jblow-stream-2020-07-23-compiler-working-small-stuff, 1:11:14] [@jblow-stream-2023-07-04-compiler-plus-ice-cream, 0:41:48]

Each polymorph is determined by one set of argument values. [@jblow-stream-2021-11-22-if-jackass-jtf41bsqmue, 1:18:58]

Invoking such a procedure copies its relevant parts, stores supplied values under names in the constants block, and then infers the copy from those values. [@jblow-stream-2020-01-08-programming-compiler-stuff, 3:15:17]

Every new set of argument types produces another compiled copy of the whole body. [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:32:26]

Each instance is an ordinary non-polymorphic procedure, and it is type-checked as one. [@jblow-stream-2019-01-11-compiler-programming-polymorphism-cleanup, 0:15:54] [@jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8, 0:39:22]

Instances are produced for the types that call sites require; when the compiler needs a type parameter during compilation, it produces an instance in which that type is fixed. [@jblow-2018-07-26-game-engine-programming-sound-hud, 0:55:15] [@jblow-stream-2019-01-29-new-years-streamve-compiler-programming, 2:23:42]

At a call site, whether an argument is constant selects which instance is called. [@jblow-stream-2021-12-10-documenting-continued, 0:17:04]

Resolving a procedure call replaces the polymorphic procedure with an instance. [@jblow-stream-2021-03-26-animation-export-plugin, 5:05:02]

An expression that may resolve differently across instances is copied separately for each one, because its names can point to different symbols. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 3:10:15] [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 3:10:27]

Whether two instances are duplicates is decided by checking their constants blocks against each other. [@jblow-2018-05-29-wrong-turn-part-1, 0:08:53]

Instances of one procedure have type blocks that are expected to match in entry count and order, with corresponding entries sharing names. [@jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup, 1:35:02]

Failing to infer a polymorphic procedure rolls back its polymorph. [@jblow-2018-05-27-compiler-debugging-autopoly-fix, 0:36:42]

## Compile-time handling

Before any instance exists, a polymorphic procedure is parsed and handled by the polymorphism machinery, but ordinary type checking is skipped for it. [@jblow-stream-2019-01-11-compiler-programming-polymorphism-cleanup, 0:13:18]

The compiler learns that a procedure is polymorphic only when its header check finishes. [@jblow-stream-2019-01-29-late-night-compiler-crash-fixes, 0:15:30]

A polymorphic procedure is held as a data structure during compilation and is not turned into executable code. [@jblow-2018-05-29-wrong-turn-part-1, 0:04:45] [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 3:09:34]

A polymorphic procedure produces code only when it is called, and it cannot produce code until its argument types are supplied. [@jblow-stream-2021-11-30-documentapalooza-day-2, 2:17:54] [@jblow-stream-2021-11-30-documentapalooza-day-2, 2:13:05]

Directives inside a polymorphic procedure are tied to instantiation: declaring the procedure alone does not trigger them. [@jblow-stream-2021-11-30-documentapalooza-day-2, 2:17:42]

A polymorphic procedure obeys lexical scoping. [@jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3, 3:04:10]

## Matching

Polymorphic variables are determined from the types that are matched against the parameters. [@jblow-2017-02-04-livestream-compiler-debugging, 0:07:33]

Matching assigns values to type variables, yet it never verifies afterward that every occurrence agrees. [@jblow-stream-2021-06-21-morning-bugsnax, 1:31:22]

Nested polymorphic expressions are meant to resolve to any depth, provided that a solution exists. [@jblow-2018-05-29-wrong-turn-part-2, 1:18:38]

Nested polymorphic matches may need several passes, since one type can depend on another type that is still unresolved. [@jblow-stream-2019-01-29-compiler-profilin, 0:23:20]

## Overload resolution

Overload resolution performs extra work for polymorphic candidates, which may require solving each candidate's polymorphism first. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:24:31] [@jblow-stream-2020-12-03-programming, 0:31:40]

A polymorphic candidate remains provisional while overloads are compared, and only the winning candidate is compiled. [@jblow-stream-2021-03-21-compiler-programming-polymorphisthmus, 1:56:42]

## Restrictions

Declaring the polymorphic variable at top level works, while declaring it inside another procedure does not. [@jblow-2018-05-29-wrong-turn-part-2, 0:00:38]

Every polymorphic variable in a procedure needs a resolved value before that procedure can be compiled into the program. [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu, 2:05:30]

A call is complete only after every type it requires has been determined. [@jblow-stream-2019-01-29-compiler-bug-fixin, 2:46:17]

A polymorphic procedure may not appear as a runtime expression, and it cannot be stored in a variable that exists at runtime. [@jblow-stream-2021-10-26-compiler-night, 0:16:25] [@jblow-stream-2021-12-10-documenting-continued, 2:56:46]

Preload code may not use polymorphic procedures, since they depend on structures still awaiting compilation. [@jblow-stream-2020-12-03-las-vegas-hotel-room-compiler-programming, 0:10:32]

## Errors

Attempting to instantiate a procedure is an error if any polymorph variable is still unsatisfied. [@jblow-2017-06-26-compiler-programming-polymorphism-cleanup-1, 1:39:53]

A procedure still polymorphic at the end of compilation is an error, because some parameter definitions were missing. [@jblow-stream-2021-03-21-morning-compiler-programming, 1:46:11]

Calling a procedure that still has unresolved polymorphism is an error. [@jblow-stream-2019-09-04-compiler-bug-divestment-program, 0:33:00]

A call to a procedure whose result stays polymorphic through an undefined type parameter is rejected, since such a result has no meaning. [@jblow-stream-2021-03-21-morning-compiler-programming, 1:03:05]

Binding a polymorphic variable to a type that is still polymorphic is reported by the compiler. [@jblow-stream-2021-03-21-morning-compiler-programming, 2:00:31]

A type-mismatch error identifies which argument does not fit the polymorphic type. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:06:42]

Matching a polymorphic array dimension against an array of non-fixed size is reported by the compiler. [@jblow-stream-2022-01-12-dangerous-nights-crew, 1:21:08]
