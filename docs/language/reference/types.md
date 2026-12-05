# Types

Built-in and user-defined types: integers, floats, bool, `any`, optional, aliases and `size_of`.

## Type syntax

A type is a symbol, and the parser reads it as an expression. [@jblow-2015-04-09-rewriting-dependency-system, 0:40:17] The compiler decides from an expression's position whether it denotes a type, so the expression need not follow a prior declaration of that type. [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 2:14:31] `#type` may precede a procedure type; the expression is then read as a type and not as a function pointer. [@reddit-2022-09-30-questions-about-jai-pt-3-iqitir7]

## Type declarations

A type definition places `::` between the name and the definition. [@jblow-2018-07-29-game-engine-programming-undo-system-improvements, 1:43:32]

```
Pid :: u32;
```

A struct type consists of the `struct` keyword and a braced member list. [@jblow-stream-2025-09-29-kick-out-jams, 0:12:45]

```
Lily_Move_Info :: struct {
    lily: *Lily;
    target_position: Vector3;
}
```

The type position in a declaration is expected to hold a constant type. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 0:51:47] A variable whose value is an instance of a struct takes that struct type. [@jblow-stream-2019-09-04-compiler-cleanups-restructurings, 1:35:31]

## Types as values

Types are first-class values; every type has the type `type`, and `type` itself has the type `type`. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:31:25] [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:31:11] A type may be assigned to a variable or passed to a procedure by value, and this includes anonymous struct and enum types. [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:55:42] [@valigo-2025-02-28-bootstrapping-my-jai-opengl-loader, 1:33:01] Any type can be anonymous. [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-2, 0:00:27] Arrays whose elements are types are permitted. [@valigo-2025-02-28-bootstrapping-my-jai-opengl-loader, 1:33:11]

## Compile-time and runtime type information

Jai is statically typed, and the types of constants, variables and expressions are known at compile time. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:04:21] [@valigo-2026-05-19-world-not-ready-jai, 0:14:35] The type of a value determines its representation and the operations that can be applied to it. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:01:50]

A type can be used and inspected at compile time and at run time. [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 3:30:52] [@reddit-2021-03-29-soa-memory-layout-still-focus-jai-gsqmqbi] At run time, a type value is an integer that identifies a type known to the compiler. [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 3:32:54] User code can construct a pointer to type information and fill it in without it matching any type the program knows. [@jblow-2022-12-21-programming-language-q-december-2022, 0:23:26] No new types come into existence while a program runs. [@jblow-clips-2026-10-19-why-cs-typedef-makes-parsing-harder, 0:06:30]

## Type identity and aliases

Jai does not use nominal typing: type checking compares types themselves, not their names, so two types that share a name are not automatically compatible. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 1:56:07] [@jblow-stream-2021-12-10-documenting-continued, 2:57:50] Aliases whose targets share one underlying type are not distinct for type checking. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 2:22:20] The name `int` stands for `S64`. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:43:59] Primitive type names such as `string`, `S32` and `Ebool` are resolved as ordinary identifiers. [@jblow-stream-2019-01-29-compiler-bug-fixin-ah9eipcyae, 1:52:10]

## Integers

Integers of different types may be combined, and integer types widen automatically. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:35] [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38mp3] Mixing integer and floating-point values is not allowed. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:35] Integer division truncates the quotient. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:05] Mismatched signedness is checked strictly by the minus operator. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line-twqxtf7vfzk, 1:49:50] A value of an unsigned type cannot be below zero, as the following comment shows. [@jblow-stream-2025-03-28-late-night-overhead-map-club, 1:05:00]

```
// overhead_map_mode is unsigned, so it's never less than 0.
```

### Overflow

Arithmetic overflow checks are enabled. [@jblow-stream-2023-09-16-nightpiler, 1:31:03] The language specifies which integer operations may wrap, and wrapping does not depend on undefined behavior. [@x-2023-08-26-1695482639350907300]

## Floating-point numbers

Float constants are written without an `F` suffix. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 1:54:36]

## Bool

Logical AND produces `true` exactly when both of its operands are `true`. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:05:11] Logical OR produces `false` exactly when both of its operands are `false`. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:05:16] Logical negation swaps `true` and `false`. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:05:01]

## any

`any` holds a value whose type need not be known when the code is written, and a single `any` can hold values of different types. [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:24:54] [@tsoding-daily-2026-06-11-stealing-ideas-from-nixos, 0:10:22] An `any` value stores its type in `any.type` and an address in `any.value`. [@jblow-2015-05-08-replacing-printf-part-3, 1:39:35] One of the fields of `any` holds runtime type information. [@tsoding-daily-2026-06-11-stealing-ideas-from-nixos, 0:11:46] The compiler implicitly casts a value to `any`, supplying a pointer to its type information and a pointer to its value. [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:12:48] `any` accepts an argument without making the enclosing procedure polymorphic. [@jblow-2017-07-23-demo-implicit-polymorphism-stronger-type-info, 0:20:49] In builds without runtime type information, the type information of an `any` argument is opaque, and it reveals neither a struct's identity nor its members. [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:54:10]

## Optional

The result of `optional` has the type of its `Code` argument. [@reddit-2026-07-20-optional-chaining-jai-1v1ljmd]

```
optional :: ($code: Code) -> code.type
```

If a null pointer occurs at the receiver or at some link of the access chain, `optional` evaluates to a zeroed value of the last member's type. [@reddit-2026-07-20-optional-chaining-jai-1v1ljmd]

## size_of

The argument of `size_of` is a type. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:25:36]

## Type restrictions

A `satisfies` check yields the checked type when that type satisfies the interface, and null otherwise. [@jblow-2015-04-02-polymorphic-procedures-part-2, 0:25:30]

## Errors

A failed type restriction makes the compiler generate an error. [@jblow-2016-03-17-demo-structs-parameters, 0:09:26] The compiler rejects `signed` when the type is `bool`. [@jblow-stream-2021-03-25-crank-session-lets-make-bytecode-debugger, 2:22:47] A `bool` cannot receive the integer literal `0` as its initial value, so the declaration below is not valid. [@reddit-2024-02-20-can-booleans-be-declared-as-0-krc9zlx]

```
value : bool = 0;
```
