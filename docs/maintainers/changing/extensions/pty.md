# Changing Pty

Notes for changing the code behind [Pty](../../../extensions/pty.md).

- Platform calls are behind `#scope_file` at the bottom of `module.jai`. Windows support would be a ConPTY branch with the same five procedures.
- Depends on `Basic` and the POSIX libc.
- Tests: `jacket test --path stdlib/Extensions/Pty` (spawns `/bin/sh`).
