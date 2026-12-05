# Compile-time procedures

Procedures that run at compile time and compiler-provided procedures.

## Execution of procedures

Routines are not compiled on the fly during program execution. [@jblow-2018-01-13-libraries-discussion, 1:06:20]

## Compiler procedures

A procedure marked `compiler` must correspond directly to a routine built into the compiler, so arbitrary procedures cannot carry that marking. [@jblow-stream-2021-03-22-compiler-fixins, 0:59:25]

## Compiler functions and types

When a compiler function runs during compile-time execution, some of these functions accept only types that the compiler itself produces. [@jblow-stream-2023-02-18-compiler-q-people, 0:32:46]

Passing a type that rests on a user-made pointer to type information, where that information does not describe a real type, to such a function produces a compiler error. [@jblow-stream-2023-02-18-compiler-q-people, 0:32:54]

## Metaprogramming

### Procedure body nodes

The result of turning a procedure body's root node into code, then reading its nodes, is a flat sequence of expressions in which procedure calls appear. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 3:05:41]

### Inspecting functions

Through a compile-time metaprogram, a function can be examined to see whether it refers to external entities. [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:57:15]

### Generated functions

Generated functions are placed at application scope, which behaves like global scope except that libraries cannot see them. [@jblow-stream-2020-06-22-metaprogramming-soa-stuff, 3:07:49]

The compiler does not place every generated function in the same scope as its originating construct. [@jblow-stream-2020-06-22-metaprogramming-soa-stuff, 3:08:17]
