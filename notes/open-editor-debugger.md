# Open: the editor's debugger

- Values cannot be changed: `jacket debug` has no `setVariable`.
- A watched value does not open into its members; it shows as one line.
- A breakpoint condition is evaluated by lldb as C++, so Jai-only forms such as `points.count` fail there.
- The panel tests have not run on macOS.
- Windows is not supported.
- A large backlog of adapter output is shifted a byte at a time, which can stall a frame.
- A rename of only letter case fails on a case-insensitive file system.
