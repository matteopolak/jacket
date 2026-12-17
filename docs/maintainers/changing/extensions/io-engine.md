# Changing Io

Notes for changing the code behind [Io](../../../extensions/io-engine.md).

## Making a change

- **New operation.** Add an `Op_Kind` (`WAIT_READABLE` is the smallest example: `sys_peek`, `poll_attempt`, `uring_submit`, `iocp_submit`, `wait_readable`). Then add a public procedure in `net.jai` or `files.jai` that fills an `Op` and calls `await_op`.
- **New backend.** Add a `Backend` member, `*_start`, `engine_submit`, `engine_cancel` and `engine_wait` cases, and `finish_op` per completion.
- **New error.** Add the `E_*` number for both OSes in `platform.jai` and a case in `error_from_code`. Append the `Io_Error` member at the end, because the enum only grows.
- **New reader or writer source.** Add the `Read_Proc`, `Write_Proc` and `Close_Proc` signatures plus `reader_of` and `writer_of` overloads in `stream.jai`. A pipe-like source checks the deadline itself.
- **New blocking primitive.** Follow `wait_on` in `sync.jai`: a stack-allocated `Waiter`, then `park`. Keep pipe and condition waits on this same path.
- **Timer conversion.** Change `deadline_after_ms` in `runtime.jai` when changing the clock representation. Do not duplicate the conversion in individual wait APIs.
- **New Windows call.** Take it from the generated bindings, `Windows_Api` (`internal/bindings/windows-api`) or `Winsock` (the `Socket` module), both imported in `win32.jai`; declare it there only when neither has it. Io keeps handles and sockets as `s64`; pass them through `as_handle` or `as_socket`.
- **Who may wake a fiber.** `wake` asserts the target is `BLOCKED`. A new caller must answer three questions: can the target be the running fiber, can it be woken twice for one park (completion plus cancel or timer), and can it be `READY`. Waiters leave their list before the wake, and `fire_timers` removes the timer before acting. Regressions: `tests/pipe.jai`, `tests/backends.jai` and `test_cancel_resolve`.
- **Gotchas.**
  - `open` and `fcntl` are variadic in C and must be declared `args: ..Any`.
  - `epoll_event` is packed on x86-64 only.
  - A raw `close` of a descriptor that went through a poll backend must use `discard_handle`.
  - `discard_pages` in `stacks.jai` uses `MADV_DONTNEED` on Linux, fresh zero pages on macOS and `DiscardVirtualMemory` on Windows. The last needs a 16 KiB stack margin (`DISCARD_MARGIN`).
  - Call `release_unused_stack()` when a fiber goes idle, not per request.

## Tests and benchmarks

Tests are in `stdlib/Extensions/Io/tests/`. `backends.jai` runs every check on each backend the system offers.

```sh
jacket bench --path stdlib/Extensions/Io
```

- Loopback benchmark cases start their own echo peer. File cases prepare cached data and open files before timing.
- `JAI_IO_BACKEND` still selects the backend. Separate file cases select inline reads or the worker pool.
- The connection cases use sixteen concurrent clients per scheduler, including a four-thread `SO_REUSEPORT` case. Listeners and long-lived echo connections are ready before timing starts.
- `Io/tests/deadline-overflow.jai` covers the large-budget boundaries, including large wire-protocol timeouts and socket readiness, so it exercises the kernel wait and not only short sleeps under a large outer budget.
- `Io/tests/sync-deadlines.jai` checks timeout removal for channels, wait groups and mutexes.

The shared-port test keeps the first worker's port-zero listener open while it publishes its chosen port through the ready barrier, and the second worker then binds that port with `reuse_port`. Keep this continuous ownership: a closed probe leaves a gap in which another test can select the port, and reuse-port binds can silently join the other test's listeners. Both workers serve the same twenty one-byte echo clients.

Unexpected setup, accept, read or write errors emit at most `PORT_DIAGNOSTIC_LIMIT` (32) `IO_PORT_FAILURE` rows, with final port, acceptance and failure counts if an operation or final check fails. Successful runs stay quiet. The helper and limit live beside the shared-port test in `tests/support/suite.jai`; change them there when adding a failure stage. Run the check with:

```sh
JAIC_STDLIB=$PWD/stdlib jacket test --path stdlib/Extensions/Io --no-doc --exact backends --interp
```
