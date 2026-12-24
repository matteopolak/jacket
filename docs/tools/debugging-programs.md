# Debugging a program

`jacket debug` builds your program and serves your editor's debugger over the [Debug Adapter Protocol](https://microsoft.github.io/debug-adapter-protocol/), on standard input and output. It controls the program with the `lldb-dap` of your machine and shows variables and expressions as Jai values. A variable not declared yet is not listed. It debugs programs that jacket builds, on Linux and macOS.

```sh
jacket debug                      # the project's program
jacket debug main.jai -- one two  # a file, with arguments for the program
jacket debug --bin server         # one of several programs of a build
```

An editor starts this command; you do not type to it. The arguments of the editor's `launch` request (`args`, `cwd`, `bin`, `stopOnEntry`) take the place of those on the command line. The compiler's messages and the program's output arrive in the debug console.

## lldb-dap

jacket does not ship it, and it needs the one of LLDB 20 or newer, which can read the program's memory. Install it with `apt install lldb-20` (Debian, Ubuntu), `dnf install lldb` (Fedora) or `xcode-select --install` (macOS), or set `JACKET_LLDB_DAP` to its path.

## Expressions

Watch, hover and the debug console take the same expressions as [the compile-time debugger](debugging-compile-time-code.md): paths, arithmetic, comparisons and casts. They only read the program's memory. In the debug console, a line that starts with a backtick is a command for lldb itself.

## What stops the program

Breakpoints, with conditions, hit counts and log points; whatever the processor traps (`debug_break`, a failed `assert`, a bad address); and a failed check of the language (bounds, null, overflow, cast, division by zero and the like), which stops at the line that failed with its message.

A value the adapter cannot type is shown as lldb has it: when two variables of one name in a procedure have different types of one name, for example.
