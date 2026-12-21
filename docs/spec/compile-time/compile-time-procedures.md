# Compile-time procedures

Procedures that run at compile time and compiler-provided procedures.

## Procedures

A procedure marked `#compiler` stands for a routine built into the compiler. Declaring one the compiler does not provide is accepted, but running it at compile time is an error (`unsupported compiler operation`). Calling any such routine when the program runs stops the program, because the compiler is not there. Routines are not compiled on the fly during program execution.[1][2]

## Compiler functions

Some compiler functions, when run during compile-time execution, accept only types that the compiler itself produces. Passing a type that rests on a user-made pointer to type information, where that information does not describe a real type, to such a function produces a compiler error.[3][4]

## Metaprogramming

The result of turning a procedure body's root node into code, then reading its nodes, is a flat sequence of expressions in which procedure calls appear. Through a compile-time metaprogram, a function can be examined to see whether it refers to external entities.[5][6]

### Generated functions

Generated functions are placed at application scope, which behaves like global scope except that libraries cannot see them. The compiler does not place every generated function in the same scope as its originating construct.[7][8]

[1]: @jblow-stream-2021-03-22-compiler-fixins 0:59:25
[2]: @jblow-2018-01-13-libraries-discussion 1:06:20
[3]: @jblow-stream-2023-02-18-compiler-q-people 0:32:46
[4]: @jblow-stream-2023-02-18-compiler-q-people 0:32:54
[5]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 3:05:41
[6]: @jblow-stream-2019-01-29-demo-constructors-destructors 1:57:15
[7]: @jblow-stream-2020-06-22-metaprogramming-soa-stuff 3:07:49
[8]: @jblow-stream-2020-06-22-metaprogramming-soa-stuff 3:08:17
