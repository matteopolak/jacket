# The editor's debugger: not merged

Paused until the next release. The branch sits on `cloud/feat/debugger`.

## What works (Linux, with lldb-dap)

- Breakpoints by gutter click or F9, saved between starts, with conditions (Shift+F9).
- Start, continue, pause, stop, restart, step over, into and out.
- Call stack and threads, variable tree, watches, hover values, program output, debug console.
- A failed build, a missing adapter and a dying adapter are reported.
- `Extensions/UI` line marks and gutter clicks, made for it (`Line_Mark`, its `id`).

## What is left

- Rebase onto `next` once `jacket debug` is there; `next` then already has the editor's lost-text fixes from this branch.
- Values cannot be changed: `jacket debug` has no `setVariable`.
- A watched value does not open into its members; it shows as one line.
- A breakpoint condition is evaluated by lldb as C++, so Jai-only forms such as `points.count` fail there.
- The panel tests have not run on macOS, and Windows is not supported.
- A large backlog of adapter output is shifted a byte at a time, which can stall a frame.

## Also open in the editor

- A rename that changes only case is fixed here but has not run on a case-insensitive file system.
- "Reveal in folder" waits for the file manager on the UI thread and does not report its failure.
- Folders opened through a link or with `..` in the path are not made canonical, so open files can be missed.
- Documents are saved by rewriting the file, not by replacing it in one step.
- A refreshed completion list can move the highlight to another item.
- Accepting a completion before its details arrive loses edits the server sends only with them.
- The language client leaves server requests other than the token refresh unanswered.
