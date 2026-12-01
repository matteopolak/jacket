# Pty

`Extensions/Pty` runs nonblocking pseudoterminal sessions on macOS and Linux. Start a shell on a PTY, read its output, send input, resize it and reap it, all without blocking a UI frame. It is `@experimental`. The [terminal example](../tools/dogfood.md) is built on it.

On Windows, `open_session` returns false, because there is no ConPTY support.

```jai
Pty :: #import "Extensions/Pty";

session, ok := Pty.open_session("/bin/sh", "printf hello", cols = 80, rows = 24);
if ok {
    defer Pty.close_session(*session);
    buffer: [4096] u8;
    while !Pty.poll_exit(*session) {
        count := Pty.read_session(*session, buffer);   // 0: nothing yet, -1: closed
        if count > 0 write_string(string.{count, buffer.data});
    }
}
```

## Running a session

- `open_session(shell, command, cols, rows)` opens a master and slave pair and forks. The child becomes a session leader with the slave as its controlling terminal, and runs `shell` (interactive, or `-c command`). The child gets `TERM=xterm-256color`. Call `open_session` before starting other threads, since it forks.
- The master descriptor is nonblocking. `read_session` returns the bytes read, `0` when nothing is waiting and `-1` at EOF or error.
- `write_session` writes what fits and returns the count. Keep the unwritten rest and retry next frame.
- `resize_session` sets the window size. The kernel signals the foreground group with `SIGWINCH`.
- `poll_exit` reaps without blocking and stores the native wait status in `status`. It is not an exit code.
- `close_session` closes the master, ends a child that is still running and reaps it. It is safe on an empty session.

Do not copy a live `Session`. Pass a pointer.

## Changing it

- Platform calls are behind `#scope_file` at the bottom of `module.jai`. Windows support would be a ConPTY branch with the same five procedures.
- The module depends on `Basic` and the POSIX libc.
- Tests: `jacket test --path stdlib/Extensions/Pty` (spawns `/bin/sh`).
