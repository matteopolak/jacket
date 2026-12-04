# Polymorphism

Polymorphic procedures and structs, `$` parameters, `#modify`, baking arguments and overloads.

## Polymorphic procedures

A procedure with a `$` type parameter determines that type when called. [@jblow-talks-2, 0:03:48]

In `add :: (p: $T, q: T) -> T`, the argument marked with `$` determines the type used to check the other arguments. [@jblow-talks-2, 0:06:03]

A polymorphic procedure can be called with a type argument. [@stream-archives-85, 2:06:06]

Polymorphic procedures are resolved at compile time, and their types must be determined by the end of the call. [@stream-archives-91, 2:46:17]

A polymorphic procedure can accept another polymorphic procedure as an argument. [@stream-archives-91, 2:45:47]

A trailing return type can make a polymorphic procedure’s return type depend on its parameter types. [@reddit-5]

A procedure remains polymorphic and cannot be called while a required type parameter is undefined. [@stream-archives-70, 1:03:05]

At the end of compilation, the compiler reports an error if a procedure still lacks enough parameter definitions to become specific. [@stream-archives-70, 1:46:11]

A polymorphic procedure must have a body. [@stream-archives-9, 2:58:28]

## `$` parameters and baking

A `$` before a procedure argument makes it a constant argument for compile-time procedure generation. [@community-videos-4, 0:13:59]

A `$` before a value marks it as constant in the compile-time scope. [@community-videos-3, 3:28:04]

`#bake_arguments` creates a procedure with the specified argument value baked in. [@stream-archives-12, 5:02:35]

`#bake_arguments` accepts named arguments when baking a polymorphic procedure. [@stream-archives-12, 4:57:25]

The compiler reports an error when a value supplied to a bake is not constant. [@stream-archives-12, 4:58:37]

A baked function accepts arguments matching the types fixed when it was baked, and a mismatched argument type produces an error. [@jblow-talks-2, 0:36:49]

## `#modify`

The `#modify` directive inserts compile-time code between a procedure or struct header and its body, where it can change polymorph variables or reject a polymorph. [@community-videos-3, 1:40:03]

A `#modify` block can return true to accept the supplied code or false to reject it. [@community-videos-3, 3:27:17]

After `#modify` changes a polymorph variable, the procedure call uses the modified value. [@community-videos-3, 1:40:03]

A `#modify` function can supply a default type for a polymorphic variable that was not specified at the call site. [@jblow-talks-2, 0:46:48]

A polymorphic function whose type variable appears only in its return type cannot be called directly unless that type is specified or `modify` provides a default. [@jblow-talks-2, 0:37:52]

## Polymorphic structs

A struct declared with parameters is polymorphic, and its type arguments must be supplied to use its type at compile time. [@stream-archives-70, 1:12:02]

Arguments to polymorphic structs can be values as well as types. [@stream-archives-12, 4:25:04]

Providing a polymorphic struct’s arguments determines the types of its members. [@stream-archives-36, 2:00:42]

A polymorphic struct is not a usable runtime data type until its type arguments are provided. [@stream-archives-36, 2:00:24]

## Overloads

Overloads are distinguished by their input parameters. [@community-videos-11, 2:03:05]

Overload resolution picks the function with the best score. [@stream-archives-65, 1:44:45]

The compiler reports an error when two overloads are exactly the same. [@community-videos-16, 1:43:14]

The compiler reports an error when a non-procedure declaration is included in an overload list. [@stream-archives-39, 1:36:18]
