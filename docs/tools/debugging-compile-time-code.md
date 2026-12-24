# Debugging compile-time code

With `jaic -debug_compile_time` your editor can stop inside the code the compiler runs while it compiles: a `#run`, a metaprogram, a build script. It speaks the [Debug Adapter Protocol](https://microsoft.github.io/debug-adapter-protocol/), so any editor with a DAP client will do.

## Start a session

```sh
jaic main.jai -debug_compile_time           # listen on 127.0.0.1 and wait for a client
jaic main.jai -debug_compile_time=5678      # listen on a fixed port
jaic main.jai -debug_compile_time=stdio     # speak the protocol on standard input and output
```

- `jacket build --debug-meta[=stdio|PORT]` is the same for a project: the build script, the metaprograms it drives and every `#run` wait for a client. `jacket check` and `jacket run` take it too.
- Nothing compiles until the client sends `configurationDone`.
- Listening prints one line on standard error, `jaic: debugger listening on 127.0.0.1:PORT token=TOKEN`. Set `JAIC_DEBUG_ADDRESS_FILE` to also get `{"host", "port", "token"}` as JSON in a file.
- The client sends the token as the `token` field of its `launch` or `attach` request. A client without it is refused and disconnected.
- In `stdio` mode, what the compiler and your code print arrives as `output` events, so it cannot corrupt the stream.
- The session ends with `exited` and `terminated`; the exit code is 0 for a compile that succeeded.

## What works today

- **Breakpoints** on lines of `.jai` files, including conditional ones (any expression `Evaluate` accepts, such as `i == 2 && total > 10`), hit counts (`3`, `>= 3`, `% 4`) and log points. A breakpoint is grey (unverified) until the procedure that holds it has been built, which happens when it is first called.
- **Stopping and going on**: continue, step over, step in, step out and pause. Stepping is by line unless the client asks for the `statement` (or `instruction`) granularity, which stops at each statement of a line such as `a := f(); b := g();`. A client sends it as `granularity` on `next`, `stepIn` and `stepOut`.
- **Columns.** Stack frames report the column of the statement they are at. A breakpoint may name a `column` and then stops at the statement that starts there; without one it stops once at the first statement of its line.
- **Call stack** of the interpreter's procedures, without generated procedures that have no source.
- **Failures.** A failed `assert`, an out-of-bounds index, a null pointer, a division by zero, a runaway recursion or an exhausted `-run_budget` stop the session as an exception with the stack intact. Continue lets the compile report it as usual.
- **Stepping out of the last frame** of a `#run` ends the step; the compile goes on.
- A client that disconnects, or dies, while the program is stopped ends the compile with `compile stopped by the debugger`.
- Raising the step budget: a session allows a hundred times the default `-run_budget`, so a runaway loop still ends; give `-run_budget` to change it.
- **Variables.** Parameters and locals of the selected frame, with their types: numbers, bools, strings, enums and flag enums, structs, unions, arrays, array views, pointers, `Any` and `Type`. A name in an inner block hides an outer one. Structs, arrays and pointers open to their members; long arrays page. A pointer that cannot be read shows `<unreadable>` and does no harm.
- **Watch, hover and the debug console** evaluate paths such as `shape.origin.x`, `numbers[i + 1]`, `pointer.*` and `label.count`, with arithmetic, bit operators, comparisons, `&&` and `||`, and casts such as `cast(u8) n` or `cast(*Point) p`. Operators group as in the language, and the right side of `&&` and `||` is read only when it decides the result. Expressions only read; calling a procedure is not supported.
- **Metaprograms and workspaces.** A breakpoint in a `#run` block, in a message loop or in a handler stops there. When a workspace's own `#run` stops, the stack ends with a dimmed `[compiler]` frame and then the metaprogram that was waiting. Stepping over `compiler_wait_for_message` runs the compiler until the next message.
- **Generated code.** Text from `#insert` or `add_build_string` is a source of its own, and you can stop and step in it like any file. A frame in text an `#insert` made names that `#insert` as the source's origin (`made by the #insert at file.jai:7:1`) and carries its file, line and column in `adapterData.insertedAt`. Stepping from a line of a file goes to each statement an `#insert` made, then back to the file after the inserted block. Stepping over a call never skips the lines after it, even when the call needs a library procedure that was not built yet.
- **Breakpoints in generated code.** The text an `#insert` makes has an address, `jai-expansion:///FILE?LINE:COLUMN:HASH`: the file with the `#insert`, its line and column (from 0), and a hash of the text. The language server's *Show generated code* opens the same address, so a breakpoint set there reaches the debugger as it is. A later build that makes the same text stops at the same line. If the text changed, the hash differs, so the breakpoint stays unverified and its message says the generated text changed. Text from `add_build_string` is named by its label (`added string 1`) and is shown through a `sourceReference`.
- **Libraries.** Breakpoints and stepping work in any source file the compile reads: the standard library, `-import_dir` modules and jacket dependencies. A step into a library call stops in the library's file, and a breakpoint in a macro stops where the macro's text is.
- With `-cache`, a debugging session does not read or write the cache: every unit, body and `#run` is made as a compile with no cache makes it, so a breakpoint in library code stops as it would otherwise.
- **Threads.** The Threads list shows every thread of the compile-time program and where it is, such as `thread 2 (lock)` for a thread waiting for a mutex. Stopping is for all of them. Variables are for the thread that stopped. Pause waits for the next statement and says so if the program is in a native call.

## In VS Code

The extension has a second debug type, `jai-compile-time`. It needs no other extension: it starts `jaic` or `jacket` as the debug adapter, so gutter breakpoints, the Run and Debug view, the call stack, Variables, Watch, hover and the debug console work as for any program. The compile's own output appears in the debug console.

- **F5 on a build script.** *Add Configuration* offers *Debug the build script*, which runs `jacket build build.jai --debug-meta=stdio`. *Debug compile time of current file* runs `jaic FILE -debug_compile_time=stdio`. *Jacket: Debug Compile-Time Code* does the same for the open file without a launch.json.
- **No launch.json.** *Debug Compile-Time Code* is also in the dropdown of the editor's Run button, next to *Run File* and *Debug File*. *Debug: Start Debugging* with *Jai (compile time)* uses the open file too. A file named `build.jai` is debugged as a build script, and a file next to a `build.jai` through `jacket build`. If `jaic` or `jacket` is missing, the message names the setting to set (`jacket.compiler.path` or `jacket.jacket.path`).
- **Attach.** `{ "type": "jai-compile-time", "request": "attach", "port": 5678, "token": "..." }` connects to a compiler that printed its listening line, for example one in a terminal started with `jacket build --debug-meta`.
- **Then the program.** Give the configuration `"followWith": "Name of a jai configuration"` and, when the compile ends without an error, the extension starts that configuration (a `jai` one debugs the program with [`jacket debug`](debugging-programs.md), or with CodeLLDB on Windows). A compound launch also works if you want both at once.
- **Generated code under its `#insert`.** When the program stops in code an `#insert` made, the extension shows that code as a peek under the `#insert`, in the file that wrote it, at the line it stopped at. Stepping back to a line of a file closes the peek. The generated document also opens as VS Code's own tab on each stop; breakpoints can be set in it, since the Jai language allows them and the document's address is the one the debugger uses.
- It needs a trusted workspace, since the compiler runs the code.

## Other editors

Any DAP client can start `jaic FILE -debug_compile_time=stdio` (or `jacket build --debug-meta=stdio`) as its adapter command, or connect to the port in listen mode with the token.

## Staying attached across rebuilds

`jacket watch --debug-meta` builds, then builds again whenever a `.jai` file in the project or in an `-import_dir` folder changes, and keeps one debug session for all of them. Attach or launch from the editor once (use `jacket watch --debug-meta=stdio` as the adapter command); the breakpoints you set stay, are set again in each build, and stop each time compile-time code reaches them. When a build ends the console says so and waits for the next edit. Disconnecting ends `jacket watch`.

- Only the stdio session is offered (`--debug-meta=PORT` is refused).
- Breakpoints set between builds are kept and show as unverified until the next build.
- Only `.jai` files below the project folder start a rebuild.
- Without `--debug-meta` the command just rebuilds on each change.

## What it costs

Nothing unless you ask for it: a compile without `-debug_compile_time` executes the same instructions as before the debugger existed. In a session, a line with a conditional breakpoint costs about 4,400 instructions each time the program passes it, so put a condition on a line a loop passes ten million times only when you can wait for it; every statement of a debugged compile also pays a small line check.

## Safety

- A listening session binds `127.0.0.1` only, serves one client, and refuses a client without the one-time token.
- The editor runs the compiler, which runs your code: open the workspace as trusted only if you trust that code.
