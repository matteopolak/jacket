# Compile-time procedures

Procedures that run at compile time and compiler-provided procedures.

## Procedures

A procedure marked `#compiler` stands for a routine built into the compiler, and a program cannot add new ones.[1] These routines can be called only inside the compiler; calling one when the built program runs stops the program.[2] Nothing is compiled while the built program runs.[3]

## Compiler functions

Some compiler functions, when run during compile-time execution, accept only types that the compiler itself produces. Passing a type that rests on a user-made pointer to type information, where that information does not describe a real type, to such a function produces a compiler error.[4][5]

## Metaprogramming

`compiler_get_nodes` on the code of a procedure body returns its expressions as a flat list, procedure calls among them; [syntax trees](../macros/syntax-trees.md) describes the call.[6] Through a compile-time metaprogram, a function can be examined to see whether it refers to external entities.[7]

### Generated functions

Functions that a metaprogram generates are placed in application scope, which is like global scope except that libraries cannot see it, and not in the file scope of the code that caused them.[8][9]

[1]: @jblow-stream-2021-03-22-compiler-fixins 0:59:25
[2]: @jblow-stream-2021-03-22-metaprogram-stuff 1:28:45
[3]: @jblow-2018-01-13-libraries-discussion 1:06:20
[4]: @jblow-stream-2023-02-18-compiler-q-people 0:32:46
[5]: @jblow-stream-2023-02-18-compiler-q-people 0:32:54
[6]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 3:05:41
[7]: @jblow-stream-2019-01-29-demo-constructors-destructors 1:57:15
[8]: @jblow-stream-2020-06-22-metaprogramming-soa-stuff 3:07:49
[9]: @jblow-stream-2020-06-22-metaprogramming-soa-stuff 3:08:17
