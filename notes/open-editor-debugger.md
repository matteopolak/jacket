# Open: the editor's debugger

- Values cannot be changed: `jacket debug` has no `setVariable`.
- A watched value does not open into its members; it shows as one line.
- A breakpoint condition is evaluated by lldb as C++, so Jai-only forms such as `points.count` fail there.
- The panel tests have not run on macOS.
- Windows is not supported.
- A large backlog of adapter output is shifted a byte at a time, which can stall a frame.
- A rename of only letter case fails on a case-insensitive file system.
- "Reveal in folder" waits for the file manager on the UI thread and does not report its failure.
- Folders opened through a link or with `..` in the path are not made canonical, so open files can be missed.
- Documents are saved by rewriting the file, not by replacing it in one step.
- A refreshed completion list can move the highlight to another item.
- Accepting a completion before its details arrive loses edits the server sends only with them.
- The language client leaves server requests other than the token refresh unanswered.
