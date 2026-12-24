# `jacket debug`: state of the branch

Not merged. The branch is `cloud/feat/debugger`.

## What works (Linux, with lldb-dap 23)

- `jacket debug` builds the program and serves an editor over the `lldb-dap` of the machine (LLDB 20 or newer).
- Breakpoints with conditions, hit counts and log points, stepping, the stack, program output and the exit code.
- Variables, watches and hovers as Jai values, typed by the scope they are listed in.
- A failed check (bounds, null, overflow, cast, division by zero) stops at its line with its message, also in optimized builds.
- F5 in VS Code debugs a jacket project with it.

## Found in review

- Fixed: globals and locals of one name; `it` of a `for_expansion` declared in another file; the editor's answer to `runInTerminal` being dropped; a dead `lldb-dap` or a bad message ending the session silently; `disconnect` followed at once by a closed stream; restart without a rebuild; `cancel` naming the wrong request; a huge array listed whole; arithmetic overflow and optimized builds not stopping; inner variable of two of one name; `exceptionInfo` without the check's message.
- Open: no type table is written for a build with a custom link command.
- Open: a metaprogram that edits the executable after linking (strip, icon) makes debugging refuse it as having no type information.

## Left to do

- macOS: never run there.
- Show only the active member of a tagged union.
- Look up members through `using`.
- Show `context` and tables as their contents.
- Setting a variable (`setVariable`).
- Conditions and log points are `lldb`'s syntax, not Jai expressions.
- Debugging one test (`jacket test`'s build and working folder).
- A working folder that is not UTF-8 panics at `launch`.
- A check's message split over two output events is cut short.
