# Compile-time execution and the metaprogram

Compile-time execution, the compiler's message loop, workspaces, code nodes and the `Compiler` interface.

## Compile-time execution

Jai runs compile-time code inside the compiler, and using the language does not require compile-time execution. [@stream-archives-45, 0:17:07] [@stream-archives-24, 1:04:31]

Compile-time programs use the same language as runtime programs. [@jblow-talks-1, 0:03:10]

Compile-time metaprogramming can inspect and modify code before compilation. [@reddit-1]

Metaprograms can inspect the whole program and modify it, including by adding code coverage instrumentation. [@jblow-streams-2, 0:54:57] [@jblow-streams-8, 1:37:03]

Compile-time metaprograms can enforce a house style that restricts which things are mutable. [@jblow-streams-13, 0:16:56]

## Compiler messages

The compiler sends metaprograms messages about compiled items, and metaprograms handle those messages. [@jblow-streams-2, 0:58:50]

After typing, the compiler sends a message describing what exists in the program and waits for recipients to see and acknowledge it. [@stream-archives-77, 2:21:01] [@stream-archives-77, 2:21:22]

`compiler_wait_for_message` can be called in a loop until no messages remain. [@stream-archives-12, 1:12:22]

## Workspaces

Each workspace provides a separate compilation context. [@community-videos-9, 0:02:55]

Workspaces have independent imports, namespaces, types, and build options, and the compiler can compile them in parallel. [@community-videos-9, 0:03:29]

A separate workspace can keep compile-time executable code apart from runtime code. [@reddit-107, 40]

`get_current_workspace()` can be passed to `get_build_options` to retrieve that workspace's build options. [@community-videos-15, 4:47:17]

```jai
get_build_options(get_current_workspace());
```

A workspace can be created without an executable name to compile a program for utility purposes without producing an executable. [@jblow-talks-1, 0:30:53]

## Code nodes and type information

A Jai procedure can receive a function's syntax tree, modify it, and return it to the compiler. [@jblow-streams-10, 0:38:00]

The compiler can receive user-submitted syntax trees that bypass the parser. [@stream-archives-23, 1:03:08]

The syntax tree representation given to metaprograms is intended to remain stable as compiler internals change. [@stream-archives-57, 1:48:44]

`Compiler.compiler_get_nodes` returns a fresh copy of code for the requested value on each call, so the copy can be destructively modified. [@community-videos-3, 3:53:44]

```jai
dummy, dummy_exprs := Compiler.compiler_get_nodes(result_code);
```

Constructed syntax tree nodes without source locations do not have file and line information for debugging. [@jblow-talks-1, 1:03:25]

`type_info(T)` returns type information whose `info.members` field is available when `T` is a struct. [@jblow-streams-8, 0:12:45]

`Type_Info` is an exported, simplified representation of a compiler type without internal implementation details. [@stream-archives-24, 3:33:10]
