# Debugging a program

`jacket debug` builds your program and serves your editor's debugger over the [Debug Adapter Protocol](https://microsoft.github.io/debug-adapter-protocol/), on standard input and output. It runs the program under the `lldb-dap` installed on your machine and shows variables and expressions as Jai values. It debugs programs that jacket builds, on Linux and macOS.

```sh
jacket debug                      # the project's program
jacket debug main.jai -- one two  # a file, with arguments for the program
jacket debug --bin server         # one of several programs of a build
jacket debug --test --exact name  # one test
```

Your editor starts this command, so you do not type into it. The `args`, `cwd`, `bin` and `stopOnEntry` of the editor's `launch` request take the place of what is on the command line. The compiler's messages and the program's output appear in the debug console.

## lldb-dap

jacket does not include `lldb-dap`. It needs the one from LLDB 20 or newer. Install it with `apt install lldb-20` (Debian, Ubuntu), `dnf install lldb` (Fedora) or `xcode-select --install` (macOS), or set `JACKET_LLDB_DAP` to its path.

## What stops the program

The program stops at your breakpoints, at anything the processor traps (`debug_break`, a failed `assert`, a bad address), and at a failed check of the language (bounds, null, overflow, cast, division by zero and the like). A failed check stops at the line that failed and shows its message.

## Breakpoints

A breakpoint can have a condition, a hit count and a log message.

- A condition is read at each hit, for example `name == "cleo" && i > 2`. If it cannot be read, the program stops and the debugger says why.
- A hit count (`3`, `== 3`, `>= 3`, `> 3`, `% 4`) counts the hits whose condition held. A breakpoint with any other hit count text is not set, and the debugger says why.
- A log point prints its message with each `{expression}` replaced by its value, and the program goes on. Write `\{` for a brace.

The program stops and resumes at each hit of such a breakpoint, so one on a line that runs very often makes the program slow.

## Expressions

Watch, hover, the debug console, conditions and log points take the same expressions as [the compile-time debugger](debugging-compile-time-code.md#expressions). In the debug console, a line that starts with a backtick is a command for lldb itself.

## Values

Variables are shown as Jai values, the same way as in [the compile-time debugger](debugging-compile-time-code.md#variables). A variable is listed from its declaration on.

Where two variables of one name in a procedure have different types that share a name, a value may be shown as lldb shows it.

## Setting a variable

You can give a variable, member or element in the Variables view a new value, written as an expression of the selected frame, such as `total * 4`, `cast(*Point) null`, or another variable of the same type, which is copied whole. An enum also takes the names of its members as they are shown, such as `GREEN` or `WRITE | EXEC`.

You cannot write a new string literal or struct value, because it would need memory in the program.

## Debugging one test

`jacket debug --test` takes the arguments of [`jacket test`](jacket-test.md) that choose and build tests, such as a name with `--exact`, `--path` for another test root, `--release` and `--seed`, and debugs the one test they select. The test is built and run as `jacket test` does it, in the same folder and environment. Its report appears in the debug console.

It debugs one `@Test` procedure on this machine, so a selection of several tests, a golden test, a doc example, `--interp` and `--runner` are refused. The `args` of the editor's `launch` request are not used, and its `env` is added to the test's.

## What it does not do

- It does not attach to a program that is already running.
- A macro call has no stack frame, so stepping over one walks through the macro's body when that is in the same file.
- Code that `#insert` generates cannot be stepped through.
- The members that `using a.b;`, a `using` of a global and a filtered `using` bring into scope are not found by their own names, so write the full path.
- In an optimized build a value may read `<optimized out>`.
