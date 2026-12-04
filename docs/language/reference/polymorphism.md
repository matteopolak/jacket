# Polymorphism

Polymorphic procedures and structs, `$` parameters, `#modify`, baking arguments and overloads.

## Polymorphic procedures

A procedure with a `$` type parameter determines that type when called. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:03:48]

In `add :: (p: $T, q: T) -> T`, the argument marked with `$` determines the type used to check the other arguments. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:06:03]

A polymorphic procedure can be called with a type argument. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 2:06:06]

Polymorphic procedures are resolved at compile time, and their types must be determined by the end of the call. [@jblow-stream-2019-01-29-compiler-bug-fixin, 2:46:17]

A polymorphic procedure can accept another polymorphic procedure as an argument. [@jblow-stream-2019-01-29-compiler-bug-fixin, 2:45:47]

A trailing return type can make a polymorphic procedure’s return type depend on its parameter types. [@reddit-2020-04-25-syntax-fokwat4]

A procedure remains polymorphic and cannot be called while a required type parameter is undefined. [@jblow-stream-2021-03-21-morning-compiler-programming, 1:03:05]

At the end of compilation, the compiler reports an error if a procedure still lacks enough parameter definitions to become specific. [@jblow-stream-2021-03-21-morning-compiler-programming, 1:46:11]

A polymorphic procedure must have a body. [@jblow-stream-2019-09-04-compiler-cleanup-patrol, 2:58:28]

## `$` parameters and baking

A `$` before a procedure argument makes it a constant argument for compile-time procedure generation. [@valigo-2026-05-19-world-not-ready-jai, 0:13:59]

A `$` before a value marks it as constant in the compile-time scope. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:28:04]

`#bake_arguments` creates a procedure with the specified argument value baked in. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 5:02:35]

`#bake_arguments` accepts named arguments when baking a polymorphic procedure. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 4:57:25]

The compiler reports an error when a value supplied to a bake is not constant. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 4:58:37]

A baked function accepts arguments matching the types fixed when it was baked, and a mismatched argument type produces an error. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:36:49]

## `#modify`

The `#modify` directive inserts compile-time code between a procedure or struct header and its body, where it can change polymorph variables or reject a polymorph. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:40:03]

A `#modify` block can return true to accept the supplied code or false to reject it. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:27:17]

After `#modify` changes a polymorph variable, the procedure call uses the modified value. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:40:03]

A `#modify` function can supply a default type for a polymorphic variable that was not specified at the call site. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:46:48]

A polymorphic function whose type variable appears only in its return type cannot be called directly unless that type is specified or `modify` provides a default. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:37:52]

## Polymorphic structs

A struct declared with parameters is polymorphic, and its type arguments must be supplied to use its type at compile time. [@jblow-stream-2021-03-21-morning-compiler-programming, 1:12:02]

Arguments to polymorphic structs can be values as well as types. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 4:25:04]

Providing a polymorphic struct’s arguments determines the types of its members. [@jblow-stream-2020-06-22-programming-compiler-stuff, 2:00:42]

A polymorphic struct is not a usable runtime data type until its type arguments are provided. [@jblow-stream-2020-06-22-programming-compiler-stuff, 2:00:24]

## Overloads

Overloads are distinguished by their input parameters. [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 2:03:05]

Overload resolution picks the function with the best score. [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 1:44:45]

The compiler reports an error when two overloads are exactly the same. [@valigo-2025-10-22-advanced-jai-metaprogramming, 1:43:14]

The compiler reports an error when a non-procedure declaration is included in an overload list. [@jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems, 1:36:18]
