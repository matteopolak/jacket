# Pty

`Extensions/Pty` runs nonblocking pseudoterminal sessions on macOS, Linux and Windows 10 version 1809 or later: start a shell, read its output, send input, resize and reap, without blocking a UI frame. On Windows the child runs on a pseudoconsole (ConPTY). It is `@experimental`. The [terminal example](../maintainers/tools/dogfood.md) is built on it.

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

- `open_session(shell, command, cols, rows)` opens a master and slave pair and forks. The child is a session leader with the slave as controlling terminal and runs `shell` (interactive, or `-c command`) with `TERM=xterm-256color`. Call it before starting other threads, since it forks.
- On Windows `open_session` creates a pseudoconsole and starts `shell` on it (`/c command` for `cmd`, else `-c command`, and interactive without a command). The child writes the escape sequences a terminal emulator reads, and `write_session` takes the bytes a terminal sends, so Enter is `\r`. It returns false when the system has no pseudoconsole or the program cannot start.
- `read_session` reads the nonblocking master. It returns the bytes read, `0` when nothing is waiting and `-1` at EOF or error. On Windows the end comes once the child has exited and its last output has been read.
- `write_session` writes what fits and returns the count. Keep the unwritten rest and retry next frame.
- `resize_session` sets the window size; the kernel sends `SIGWINCH` to the foreground group.
- `poll_exit` reaps without blocking and stores the native wait status in `status`. On macOS and Linux it is not an exit code; on Windows it is.
- `close_session` closes the master, ends a running child and reaps it. It is safe on an empty session.

Do not copy a live `Session`. Pass a pointer.
