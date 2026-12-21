# Syntax trees and code nodes

The `Code_*` node types, getting nodes and modifying syntax trees.

## Code nodes

Code nodes can be seen only at compile time by default. The compiled program omits them, so by default a running program cannot reach its own syntax tree.[1][2]

## Syntax tree nodes

Each syntax tree node holds the information the parser produced for it, along with information that later stages add, such as the result of type checking. Each node records its own type directly. Generating the tree does not require any type to be known, and every node keeps a pointer to its load directive.[3][4][5][6]

## Getting syntax trees

`compiler_get_nodes` accepts a requested value and returns its code as a syntax tree. It can be applied to a macro expansion. When the value is a procedure header, the returned nodes are those of the header's body, reachable through `body`, and the result is a null pointer if that body has already been compiled.[7][8]

Each call returns a new copy of the code it was given, and that copy may be modified destructively. The expressions of the code tree are returned as a flattened array, and the call produces two results.[9][10][11]

```jai
dummy, dummy_exprs := Compiler.compiler_get_nodes(result_code);
```

## Modifying syntax trees

The compiler lets code read and modify a procedure's syntax tree and then recompile that procedure. User code can intercept code after inference, alter its syntax tree, and pass it back to the inference stage. A procedure can also take the syntax tree of a function, change it, and return it to the compiler.[12][13][14]

### Sources of syntax trees

Syntax trees can reach the compiler from sources besides the parser. A user-submitted tree may skip parsing entirely.[15][16]

### Metaprogram representation

Changing the syntax tree inside a metaprogram makes compilation slower. The compiler gives metaprograms a remapped representation of the syntax tree. It exports a protocol-stable form so that the compiler can evolve while programs built on it keep working.[17][18][19]

[1]: @jblow-stream-2021-07-21-discussion-about-notes 1:40:00
[2]: @jblow-stream-2021-12-10-documenting-continued 1:13:33
[3]: @jblow-clips-2026-10-24-hidden-cost-sharing-compilers-syntax-tree 0:07:22
[4]: @jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove 1:35:58
[5]: @jblow-2015-04-09-rewriting-dependency-system 0:39:55
[6]: @jblow-stream-2019-01-29-im-not-sleeping-right-now-so 2:27:11
[7]: @jblow-stream-2026-01-27-compilersgiving 2:15:01
[8]: @jblow-stream-2022-03-10-twitch-partner-swag-unboxing 1:27:31
[9]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 3:53:44
[10]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 4:03:18
[11]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 4:40:49
[12]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 3:23:11
[13]: @jblow-2016-03-04-demo-code-modification 0:08:12
[14]: @jblow-2020-04-06-programming-discussion-speed-w-special-guest 0:38:00
[15]: @jblow-2020-04-06-programming-discussion-speed-w-special-guest 0:38:11
[16]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 1:03:08
[17]: @jblow-stream-2021-07-21-discussion-about-notes 2:19:37
[18]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:28:34
[19]: @jblow-clips-2026-09-29-jonathan-blow-visualizing-code-complexity 0:04:17
