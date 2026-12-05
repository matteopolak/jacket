# Syntax trees and code nodes

The `Code_*` node types, getting nodes and modifying syntax trees.

## Syntax tree representation

The term AST refers to an abstract syntax tree. [@tsoding-daily-2021-06-02-what-loops-actually-compile, 0:04:57]

Generating the tree does not require the type of any expression to be known. [@jblow-2015-04-09-rewriting-dependency-system, 0:39:55]

Before bytecode is built, the compiler works on a syntax tree and holds no symbol table. [@jblow-stream-2021-03-21-lets-improve-compiler, 4:02:33]

Type information is resolved for each AST operation, the tree is converted to an internal bytecode form, and that bytecode is either interpreted or compiled to machine code. [@jblow-stream-2019-01-29-cbi-compiler-bug-investigation, 0:08:00]

The program that prints syntax trees is defined by the compiler and must match the compiler's implementation. [@janpaul123-2021-02-10-jp-plays-jai-twitch-stream-2020-lydpai40x54, 2:22:34]

## Node structure

Each node records its own type. [@jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove, 1:35:58]

Each node holds both data produced by parsing and data computed by later phases, such as type checking. [@jblow-clips-2026-10-24-hidden-cost-sharing-compilers-syntax-tree, 0:07:22]

Each node references its load directive through a pointer. [@jblow-stream-2019-01-29-im-not-sleeping-right-now-so, 2:27:11]

When moving down an expression tree, traversal alternates between the left and right side. [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 1:48:31]

## Retrieving nodes with compiler_get_nodes

Every invocation of `compiler_get_nodes` produces a new syntax tree, and the copy made for the requested value may be altered in place. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 4:40:49] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:53:44]

The expressions in the code tree come back as a flattened array. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 4:03:18]

Passing `proc_call` to `compiler_get_nodes` yields the root of the code tree together with an array holding the expressions. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:47:19]

```jai
root, expressions := Compiler.compiler_get_nodes(proc_call);
```

`compiler_get_nodes` can be applied to the result of a macro expansion. [@jblow-stream-2026-01-27-compilersgiving, 2:15:01]

When given a procedure header, `compiler_get_nodes` yields the nodes of that header's body, reached through `body` on the header, or a null pointer if the body has already been compiled. [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 1:27:31]

## Compile-time availability

Code nodes are visible at compile time only by default, and they are not included in the runtime program. [@jblow-stream-2021-07-21-discussion-about-notes, 1:40:00]

At runtime, a program carries no syntax tree by default. [@jblow-stream-2021-12-10-documenting-continued, 1:13:33]

## Modifying syntax trees

A procedure's syntax tree can be read, modified, and recompiled. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 3:23:11]

A procedure may accept the syntax tree of a function, change it, and send it back to the compiler. [@jblow-2020-04-06-programming-discussion-speed-w-special-guest, 0:38:00]

After inference, user code can intercept the code, change its tree, and hand it back to inference. [@jblow-2016-03-04-demo-code-modification, 0:08:12]

Syntax trees reach the compiler from sources other than the parser, including user-submitted trees that skip parsing. [@jblow-2020-04-06-programming-discussion-speed-w-special-guest, 0:38:11] [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 1:03:08]

Modifying a syntax tree within a metaprogram makes compilation slower. [@jblow-stream-2021-07-21-discussion-about-notes, 2:19:37]

A protocol-stable form of the program's syntax tree is exported, so that internal changes to the compiler do not break user programs. [@jblow-clips-2026-09-29-jonathan-blow-visualizing-code-complexity, 0:04:17]
