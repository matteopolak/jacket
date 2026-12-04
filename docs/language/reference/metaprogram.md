# Compile-time execution and the metaprogram

Compile-time execution, the compiler's message loop, workspaces, code nodes and the `Compiler` interface.

## Compile-time execution

Jai runs compile-time code inside the compiler, and using the language does not require compile-time execution. [@jblow-stream-2021-03-25-crank-session-lets-make-bytecode-debugger, 0:17:07] [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 1:04:31]

Compile-time programs use the same language as runtime programs. [@jblow-2016-03-04-demo-code-modification, 0:03:10]

Compile-time metaprogramming can inspect and modify code before compilation. [@reddit-2026-11-11-sell-me-jai-19shdn16etepx]

Metaprograms can inspect the whole program and modify it, including by adding code coverage instrumentation. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 0:54:57] [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 1:37:03]

Compile-time metaprograms can enforce a house style that restricts which things are mutable. [@jblow-2018-02-05-super-stream-sunday-more-compiler-debugging, 0:16:56]

## Compiler messages

The compiler sends metaprograms messages about compiled items, and metaprograms handle those messages. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 0:58:50]

After typing, the compiler sends a message describing what exists in the program and waits for recipients to see and acknowledge it. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:21:01] [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:21:22]

`compiler_wait_for_message` can be called in a loop until no messages remain. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 1:12:22]

## Workspaces

Each workspace provides a separate compilation context. [@valigo-2026-06-16-power-simplicity-jai, 0:02:55]

Workspaces have independent imports, namespaces, types, and build options, and the compiler can compile them in parallel. [@valigo-2026-06-16-power-simplicity-jai, 0:03:29]

A separate workspace can keep compile-time executable code apart from runtime code. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 40]

`get_current_workspace()` can be passed to `get_build_options` to retrieve that workspace's build options. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:47:17]

```jai
get_build_options(get_current_workspace());
```

A workspace can be created without an executable name to compile a program for utility purposes without producing an executable. [@jblow-2016-03-04-demo-code-modification, 0:30:53]

## Code nodes and type information

A Jai procedure can receive a function's syntax tree, modify it, and return it to the compiler. [@jblow-2020-04-06-programming-discussion-speed-w-special-guest, 0:38:00]

The compiler can receive user-submitted syntax trees that bypass the parser. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 1:03:08]

The syntax tree representation given to metaprograms is intended to remain stable as compiler internals change. [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 1:48:44]

`Compiler.compiler_get_nodes` returns a fresh copy of code for the requested value on each call, so the copy can be destructively modified. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:53:44]

```jai
dummy, dummy_exprs := Compiler.compiler_get_nodes(result_code);
```

Constructed syntax tree nodes without source locations do not have file and line information for debugging. [@jblow-2016-03-04-demo-code-modification, 1:03:25]

`type_info(T)` returns type information whose `info.members` field is available when `T` is a struct. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:12:45]

`Type_Info` is an exported, simplified representation of a compiler type without internal implementation details. [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 3:33:10]
