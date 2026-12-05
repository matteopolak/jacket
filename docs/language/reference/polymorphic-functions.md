# Polymorphic functions

Declaring and calling polymorphic functions and routines.

## Definition

Jai supports polymorphism that is resolved at compile time. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 0:19:10]

A polymorphic function is a function with a polymorphic argument. [@jblow-stream-2019-01-29-big-structural-change-again-compiler-uh, 0:31:08]

A polymorphic procedure is a more general form of a regular procedure, not a construct limited to particular contexts. [@jblow-2016-05-21-demo-iterators-overloading-x-polymorphism, 0:56:10]

Whether a function is polymorphic cannot be determined from its syntax. [@jblow-2018-05-29-robustness-advanced-polymorphism-cases, 1:15:10]

Polymorphism and generics depend on mechanisms such as overload resolution and are tightly bound to them. [@lambdaconf-2024-06-13-interview-jonathan-blow-lambdaconf-2024, 0:12:42]

Generics in Jai are distinct from macros. [@jblow-2014-11-12-namespaces-using-part-1, 1:12:50]

## Parameters

A generic procedure parameter can be declared with `$T`, and `#assert` can restrict which types it accepts. [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 2:55:06]

The declaration below restricts `T` to `float`, `float64` and `int` through `#assert`. [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 2:55:06]

```jai
slider :: (_r: Rect, value: *$T, min: T, max: T, theme: *Slider_Theme, prefix := "", suffix := "", identifier: s64 = 0, loc := #caller_location) -> bool {
#assert (T == float) || (T == float64) || (T == int);
```

In a polymorphic function, `$T` serves as a polymorphic type both for parameters and for results. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:27:36]

## Instances and calls

### Generation

The compiler generates a polymorphic instance from the type-checking requirements of a call, so an argument can cause an instance for a particular type. [@jblow-stream-2021-03-24-how-score, 0:34:42]

Instantiating a polymorphic function for a type makes the compiler build a new syntax tree for it and pass that tree through the pipeline again. [@jblow-2020-03-30-discussion-making-programming-language-parsers, 2:02:23]

### Argument types

A polymorphic function can accept `U64` or `S64` arguments. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line-twqxtf7vfzk, 2:14:51]

The compiler attempts the procedure for each of the argument types covered, which include integers, strings, structs and pointers. [@jblow-2016-05-21-demo-iterators-overloading-x-polymorphism, 0:53:37]

### Specialization

Each instance is a separate copy of the polymorphic function, with its types filled in independently for each instantiation, and each call yields a fully specialized procedure with its type parameters already resolved. [@jblow-stream-2019-01-29-game-engine-programming-animation-control, 1:10:11] [@jblow-stream-2021-11-30-documentapalooza-day-2, 1:46:42]

Its equivalence to a non-polymorphic procedure does not rest on the optimizer. [@jblow-stream-2021-11-30-documentapalooza-day-2, 1:46:42]

The body of a polymorphic function is skipped by the compiler. [@jblow-2018-05-27-serious-lambda-refactor-part-1, 0:43:45]

### Caching

For each set of argument types, the compiler processes a polymorphic function a single time, keeps the generated result, and once a version exists for those arguments, finds it quickly. [@jblow-2016-05-21-q-iterators-overloading-x-polymorphism, 0:16:05] [@jblow-2016-05-21-q-iterators-overloading-x-polymorphism, 0:16:40]

Calls with the same type arguments refer to one function instance, because the compiler deduplicates instances. [@jblow-2019-08-18-compiler-q-macros-iteration, 0:28:24] [@jblow-stream-2020-06-22-morning-compiler-improvement, 1:46:00]

## Passing polymorphic functions

Polymorphic functions may be handed over as arguments. [@jblow-stream-2019-01-29-big-structural-change-again-compiler-uh, 0:33:00]

A polymorphic function may take another polymorphic function as an argument, provided the call gives enough information to fix every type. [@jblow-stream-2019-01-29-compiler-bug-fixin, 2:46:25]

Passing a polymorphic function to a non-polymorphic procedure as an argument fixes its type parameter at that call. [@jblow-2016-09-01-demo-quick-lambdas-looping-polymorph-solver, 0:11:17]

A polymorphic function and a non-polymorphic one can stand in for each other. [@lambdaconf-2024-06-13-interview-jonathan-blow-lambdaconf-2024, 0:13:25]

Currying can be carried out entirely at compile time, fixing constant values into a more general signature. [@lambdaconf-2024-06-13-interview-jonathan-blow-lambdaconf-2024, 0:13:16]

Polymorphic functions map over arrays while type checking still applies. [@jblow-2015-04-02-polymorphic-procedures-part-2, 0:59:43]

A recursive polymorphic function can be compiled when it operates on integer or floating-point types. [@jblow-2015-04-02-polymorphic-procedures-part-2, 0:28:47]

## Limits

A non-polymorphic function cannot operate on a lambda whose type changes with the size of its captures. [@x-2020-03-04-1235291894130905088]

Type determination at compile time cannot rely on a value that is known only during execution. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line-twqxtf7vfzk, 1:29:55]

Resolving a polymorphic function can take unbounded time. [@jblow-2020-03-30-discussion-making-programming-language-parsers, 2:02:42]
