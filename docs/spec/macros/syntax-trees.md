# Syntax trees and code nodes

The `Code_*` node types, getting nodes and modifying syntax trees.

## Code nodes

Code nodes can be seen only at compile time by default. The compiled program omits them, so by default a running program cannot reach its own syntax tree.[1][2]

## Syntax tree nodes

Each syntax tree node holds the information the parser produced for it, along with information that later stages add, such as the result of type checking. Parsing a program needs no type information. The nodes a metaprogram receives for type checked code carry the type of each expression.[3][4][5][6]

## Node locations

A node records the file it was read from and where it starts (`l0`, `c0`) and ends (`l1`, `c1`) in it. Lines and columns count from 1, columns count bytes, and the end column is one past the last byte.[7][8]

An expression written inside parentheses has no node of its own for them: the node inside them has the flag `IS_PARENTHESIZED` in `node_flags`.[9]

Comments are not part of the syntax tree.[10][11] A metaprogram that needs a comment reads the source file and uses a node's location to find the comment beside it.[12][8]

## Getting syntax trees

`compiler_get_nodes` takes a `Code` value and returns its syntax tree. It returns two results: the root node and a flat array of the expressions. Each call returns a new copy of the code, which may be modified destructively.[13][14][15]

```jai
dummy, dummy_exprs := Compiler.compiler_get_nodes(result_code);
```

When the value is a procedure header, the call also produces the nodes of the procedure's body, which are reached through the header's `body_or_null`. This happens only if the body has already been compiled. Otherwise `body_or_null` is null, and the call does not wait for the body.[16]

When the value is a macro expansion, the result does not include the expanded block of the macro.[17]

With `code_of`, a program can inspect its own procedures without a separate metaprogram. The types that a metaprogram sees on the nodes are not available this way.[16]

## Modifying syntax trees

The compiler lets compile-time code read a procedure's syntax tree, change it and submit it again. A procedure's tree can be intercepted after type inference and passed back to the inference stage.[18][19][20]

### Sources of syntax trees

Syntax trees can reach the compiler from sources besides the parser. A user-submitted tree may skip parsing entirely.[21][22]

### Metaprogram representation

Changing the syntax tree inside a metaprogram makes compilation slower. The compiler gives metaprograms a remapped representation of the syntax tree. It exports a protocol-stable form so that the compiler can evolve while programs built on it keep working.[23][6][5]

[1]: @jblow-stream-2021-07-21-discussion-about-notes 1:40:00
[2]: @jblow-stream-2021-12-10-documenting-continued 1:13:33
[3]: @jblow-clips-2026-10-24-hidden-cost-sharing-compilers-syntax-tree 0:07:22
[4]: @jblow-2015-04-09-rewriting-dependency-system 0:39:55
[5]: @jblow-clips-2026-09-29-jonathan-blow-visualizing-code-complexity 0:04:17
[6]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:28:34
[7]: @kevinw/peel-c94c182cff8 src/ui/persist_controls.jai:166
[8]: @ostef/ohmygui-fc4bed604cb generate_docs.jai:208
[9]: @ostef/vk-engine-416c41e440c Modules/Build_Utils/generate_api.jai:151
[10]: @jblow-stream-2021-11-22-if-jackass 0:58:20
[11]: @jblow-stream-2022-07-11-bananas-resurrection 4:00:19
[12]: @jblow-stream-value 1:52:55
[13]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 3:53:44
[14]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 4:03:18
[15]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 4:40:49
[16]: @jblow-stream-2022-03-10-twitch-partner-swag-unboxing 1:27:31
[17]: @jblow-stream-2026-01-27-compilersgiving 2:13:18
[18]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 3:23:11
[19]: @jblow-2016-03-04-demo-code-modification 0:08:12
[20]: @jblow-2020-04-06-programming-discussion-speed-w-special-guest 0:38:00
[21]: @jblow-2020-04-06-programming-discussion-speed-w-special-guest 0:38:11
[22]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 1:03:08
[23]: @jblow-stream-2021-07-21-discussion-about-notes 2:19:37
