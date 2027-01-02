# Debugging compile-time code

With `jaic -debug_compile_time` your editor can stop inside the code that runs while your program compiles: a `#run`, a metaprogram or a build script. It uses the [Debug Adapter Protocol](https://microsoft.github.io/debug-adapter-protocol/), so any editor with a DAP client works.

## Start a session

```sh
jaic main.jai -debug_compile_time           # listen on 127.0.0.1 and wait for a client
jaic main.jai -debug_compile_time=5678      # listen on a fixed port
jaic main.jai -debug_compile_time=stdio     # speak the protocol on standard input and output
```

For a project, `jacket build --debug-meta[=stdio|PORT]` does the same, and the build script, its metaprograms and every `#run` wait for a client. `jacket check` and `jacket run` take the option too.

Nothing compiles until the client is ready. When listening, one line on standard error gives the port and a one-time token: `jaic: debugger listening on 127.0.0.1:PORT token=TOKEN`. Set `JAIC_DEBUG_ADDRESS_FILE` to also get `{"host", "port", "token"}` as JSON in a file. The client sends the token as the `token` field of its `launch` or `attach` request, and is refused without it.

In `stdio` mode, what the compiler and your code print appears in the debug console. The exit code is 0 for a compile that succeeded.

## In VS Code

The extension has a debug type for this, `jai-compile-time`. It needs no other extension. Breakpoints, the call stack, Variables, Watch, hover and the debug console work as for any program, and the compile's output appears in the debug console. The workspace must be trusted, because compiling runs your code.

You can start it in these ways:

- *Add Configuration* offers *Debug the build script*, which runs `jacket build build.jai --debug-meta=stdio`, and *Debug compile time of current file*.
- Without a `launch.json`, *Debug Compile-Time Code* is in the menu of the editor's Run button, and *Jacket: Debug Compile-Time Code* is in the command palette. A file named `build.jai` is debugged as a build script, and a file next to a `build.jai` through `jacket build`.
- To connect to a compiler you started yourself, use `{ "type": "jai-compile-time", "request": "attach", "port": 5678, "token": "..." }`.

If `jaic` or `jacket` is not found, the message names the setting to change (`jacket.compiler.path` or `jacket.jacket.path`).

To debug the program after the compile, add `"followWith": "Name of a jai configuration"`. When the compile ends without an error, the extension starts that configuration.

When the program stops in code that an `#insert` made, the extension shows that code under the `#insert`. You can set breakpoints in it.

## Other editors

Start `jaic FILE -debug_compile_time=stdio` (or `jacket build --debug-meta=stdio`) as the adapter command, or connect to the port with the token.

## Breakpoints and stepping

Breakpoints work in any `.jai` file the compile reads, including the standard library, `-import_dir` modules and dependencies. A breakpoint may have a condition (such as `i == 2 && total > 10`), a hit count (`3`, `== 3`, `>= 3`, `> 3`, `% 4`) or a log message with `{expression}` parts, where `\{` is a brace. A breakpoint is shown as unverified until the procedure that holds it has been built, which happens when it is first called.

You can continue, step over, step in, step out and pause. Stepping is by line, or by statement if your editor asks for that. A breakpoint may also name a column to stop at one statement of a line. Stepping out of the last frame of a `#run` lets the compile go on.

A failed `assert`, an index out of bounds, a null pointer, a division by zero or a runaway recursion stops the session with the call stack intact. When you continue, the compile reports the error as usual.

A session allows a hundred times the usual `-run_budget`, so that a runaway loop still ends. Give `-run_budget` to change that. A conditional breakpoint on a line that runs very often makes the compile slow.

## Variables

Variables lists the parameters and locals of the selected frame with their types. Structs, arrays and pointers open into their members, and long arrays are shown in pages.

- A tagged union shows the members that its tag selects.
- A `Table` shows and opens into its entries by key. Its members, such as `ages.count`, still answer to their names.
- `context` shows the members of its base directly, followed by the ones the program added.
- A member reached through `using` answers to its own name, such as `door.id` for `Door :: struct { using entity: Entity; }`. The members that a `using` local or parameter brings into scope do too, unless the `using` has a filter.
- A pointer that cannot be read shows `<unreadable>`.

## Expressions

Watch, hover and the debug console take paths such as `shape.origin.x`, `numbers[i + 1]`, `pointer.*` and `label.count`, with arithmetic, bit operators, comparisons, `&&` and `||`, and casts such as `cast(u8) n` or `cast(*Point) p`. Operators group as they do in the language.

`p.*` reads what `p` points to. `*p`, which takes an address in source, is refused. The right side of `&&` and `||` is read only when it decides the result. Expressions only read memory, so you cannot call a procedure.

## Threads, metaprograms and generated code

The Threads list shows every thread of the compile-time program and where it is. Stopping stops all of them, and Variables shows the thread that stopped.

A breakpoint in a `#run` block, a message loop or a message handler stops there. Stepping over `compiler_wait_for_message` runs the compiler until the next message.

Code from `#insert` or `add_build_string` can be stopped and stepped in like any file, and the stack says which `#insert` made it. A breakpoint set in generated code keeps working in later builds as long as the generated text stays the same. The language server's *Show generated code* opens the same text.

## Staying attached across rebuilds

`jacket watch --debug-meta` builds again whenever a `.jai` file in the project or in an `-import_dir` folder changes, and keeps one debug session for all the builds. Use `jacket watch --debug-meta=stdio` as the adapter command. Your breakpoints stay and are set again in each build. Disconnecting ends `jacket watch`.

Only `stdio` works with `jacket watch`. Breakpoints that you set between builds show as unverified until the next build.

## Safety

A listening session accepts connections from your own machine only, serves one client and requires the one-time token. Compiling runs your code, so debug only code you trust.
