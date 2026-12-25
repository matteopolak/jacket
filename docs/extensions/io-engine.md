# Io

`Extensions/Io` runs cooperative fibers on a per-thread scheduler and gives them IO that reads like blocking calls on top of a completion engine: TCP, UDP, Unix sockets, files, name lookups, deadlines and cancellation, with `Channel(T)`, `Wait_Group`, `Fiber_Mutex`, `Condition` and `with_grace` for the fibers, and a common `Reader` and `Writer` over files, TCP and pipes. The engine is io_uring or epoll on Linux, kqueue on macOS and completion ports on Windows, with IoRing for files where it exists. The module uses fiber intrinsics and is a compile error on wasm, and the rules it shares with TLS, HTTP and Json are in the [README](README.md#conventions-of-io-tls-http-and-json).

```jai
#import "Basic";
Io :: #import "Extensions/Io";

handle :: (conn: Io.Tcp_Stream) {
    defer Io.close(conn);
    buffer: [4096] u8;
    while true {
        count, error := Io.read(conn, buffer);
        if error != .NONE || count == 0 return;       // 0 is the peer closing
        Io.write(conn, array_view(buffer, 0, count)); // sends all of it
    }
}

main :: () {
    Io.io_run(() {
        listener, error := Io.tcp_listen("127.0.0.1:0");
        assert(error == .NONE);
        defer Io.close(listener);
        Io.spawn(serve, listener);

        address, _ := Io.local_address(listener);
        client, failure := Io.connect(address);
        assert(failure == .NONE);
        defer Io.close(client);

        Io.write(client, cast([] u8) "ping");
        buffer: [4] u8;
        count, _ := Io.read_full(client, buffer);
        print("got %\n", string.{ count, buffer.data });
    });
}

serve :: (listener: Io.Tcp_Listener) {
    conn, error := Io.accept(listener);
    if error == .NONE handle(conn);
}
```

```text
got ping
```

Everything that waits has to run on a fiber inside `io_run`. A wait blocks only that fiber and returns its result with an `Io_Error`.

## Fibers

`io_run(proc)` returns when the root fiber does, canceling and draining the rest. The scheduler lives in `context.io_scheduler` and runs on the thread's own stack, fibers never moving between threads, and `io_run_threads(n, proc)` runs one per thread (listen with `reuse_port = true` in each). With nothing ready the thread waits in the engine until the next timer, and with nothing ready, no timers and nothing pending the program prints a deadlock message and exits 1. `cancel(handle)` gives that fiber `.CANCELED` from then on, a closed channel is `.CLOSED` and a stale `Fiber_Handle` is ignored. Each fiber gets a copy of the spawner's `context` with its own temporary storage, and `in_scheduler()` says whether code is on one. `make_pipe()` returns two connected in-memory `*Pipe_Stream` ends, which is how the [HTTP test client](http-server.md#testing) runs without a socket, and `release_unused_stack()` gives the pages below the running frames back to the system, for a fiber about to wait a long time.

Each fiber's stack has a guard region, and overflowing it ends the program with `fatal: fiber stack overflow` (exit code 139), reported on POSIX by a signal handler on an alternate stack. Windows delivers the exception on the overflowing stack, so the guard holds 128 KiB of ordinary memory for the dispatcher below a `PAGE_GUARD` page and a vectored handler (`overflow.jai`) reports it; without that room the process ends with a bare `0xC0000005`.

A `Wait_Group` counts fibers so that one can wait for the rest. `add` the count before spawning them, each calls `done` as it finishes, and `wait` blocks until the count is back to zero:

```jai
#import "Basic";
Io :: #import "Extensions/Io";

finished: Io.Wait_Group;
total: int;

main :: () {
    Io.io_run(() {
        numbers := int.[1, 2, 3];
        Io.add(*finished, numbers.count);
        for *numbers Io.spawn(work, it);

        Io.wait(*finished);
        print("total %\n", total);
    });
}

work :: (number: *int) {
    Io.sleep(number.*);
    total += number.*;
    Io.done(*finished);
}
```

```text
total 6
```

## Channels

A `Channel(T)` carries values between fibers. `make_channel(T, capacity)` returns a `*Channel(T)`; `send` blocks while it is full, `recv` blocks while it is empty and returns the value with an `Io_Error`, and `try_send` and `try_recv` never block. After `close`, `send` fails with `.CLOSED` and `recv` returns what is buffered, then `.CLOSED`. `free` it once no fiber waits on it:

```jai
#import "Basic";
Io :: #import "Extensions/Io";

main :: () {
    Io.io_run(() {
        words := Io.make_channel(string, 8);
        defer Io.free(words);

        Io.spawn(produce, words);

        while true {
            word, error := Io.recv(words);
            if error != .NONE break;
            print("%\n", word);
        }
    });
}

produce :: (words: *Io.Channel(string)) {
    Io.send(words, "one");
    Io.send(words, "two");
    Io.close(words);
}
```

```text
one
two
```

## Lines

`make_line_reader(source, limit)` reads lines from any `Reader`, and `read_line` returns one without its ending, then `.END_OF_FILE` at the end. The line points into the reader's buffer, so copy it to keep it past the next call, and `free` the reader when done:

```jai
#import "Basic";
Io :: #import "Extensions/Io";

main :: () {
    Io.io_run(() {
        near, far := Io.make_pipe();
        defer Io.close(far);

        Io.write(near, "alpha\nbeta\n");
        Io.close(near);

        lines := Io.make_line_reader(Io.reader_of(far));
        defer Io.free(*lines);

        while true {
            line, error := Io.read_line(*lines);
            if error != .NONE break;
            print("[%]\n", line);
        }
    });
}
```

```text
[alpha]
[beta]
```

## Readers, writers and deadlines

`Reader` and `Writer` are small vtables, so sources can be added, a TLS stream being one, and `reader_of` and `writer_of` wrap `*Io_File`, `Tcp_Stream` and `*Pipe_Stream`. They offer `read` (0 is the end), `read_full`, `write` (all of it), `write_some`, `close`, `wait_readable` (returns when a read wouldn't wait, which the HTTP server uses to keep idle connections without buffers), `read_all` and `read_json`; `read_file` and `write_file` take a path. A reader and writer over one TCP stream share the connection, so close only one. A closed socket or file stays closed: every copy of it, and its reader and writer, gives `.CLOSED`, also once the system has given its number to another. Closing suspends the calling fiber until the system has closed, unless you pass `now = true`, so other fibers run meanwhile: a loop that closes the streams of a list they edit walks a copy of it.

```jai fragment
file, error := Io.open_file("log.txt", .READ);
defer Io.close(*file);
source := Io.reader_of(*file);
rest, error = Io.read_all(source);
Io.with_deadline(2000, #code { count, error = Io.read(source, buffer); });   // .TIMED_OUT
```

`write` takes a `[] u8` or a `string`. A bare `.{ count, data }` could be either, so write its type, `([] u8).{ count, data }` or `string.{ count, data }`:

```jai
#import "Basic";
Io :: #import "Extensions/Io";

main :: () {
    Io.io_run(() {
        near, far := Io.make_pipe();
        defer Io.close(near);
        defer Io.close(far);

        text := "hello, world";
        Io.write(near, string.{ 5, text.data });
        buffer: [16] u8;
        count, _ := Io.read(far, buffer);
        print("%\n", string.{ count, buffer.data });
    });
}
```

```text
hello
```

`open_stream_file(path)` opens a terminal, FIFO or `/dev/stdin` for non-blocking reads from the current position, so a fiber can wait for a line without stalling others. It's POSIX only (`.UNSUPPORTED` on Windows) and the descriptor stays non-blocking while open, so nothing else should read it meanwhile; closing a duplicated stdin restores its flags. Whichever end of a FIFO is opened first, for reading or writing, waits for the other without stalling the thread.

`with_deadline` limits every IO call and `sleep` in its block, the earlier one winning when they nest, and an expired deadline fails a call before it starts. The body is a `#code` argument, so assign to variables declared before it and don't `return` inside. Blocking channel, wait group, mutex and `Condition` operations return `.TIMED_OUT` when their budget expires, though one that's ready completes without waiting. `cancel(fiber)` ends the fiber's current IO with `.CANCELED` and fails later IO the same way, `with_grace(ms, #code {...})` runs cleanup after a deadline or cancel with its own limit, a cancel arriving meanwhile applying when the outermost grace ends, and a `notify_one` or `notify_all` with no waiter is lost, so loop on your own state. `lock` returns without taking the mutex on `.CANCELED` or `.TIMED_OUT`, so check its result before `unlock`; jailint warns when you ignore it. A budget too large for the scheduler's nanosecond clock saturates rather than wrapping.

## UDP

`udp_bind("127.0.0.1:0")` opens a socket for any peer, with `send_to` and `receive_from`. `udp_connect("host:port")` opens one for a single peer, with `send` and `receive`. `close` and `local_address` work as on TCP, and so do `with_deadline` and `cancel`.

```jai
#import "Basic";
Io :: #import "Extensions/Io";

main :: () {
    Io.io_run(() {
        server, error := Io.udp_bind("127.0.0.1:0");
        assert(error == .NONE);
        defer Io.close(server);

        address, _ := Io.local_address(server);
        client, failure := Io.udp_connect(address);
        assert(failure == .NONE);
        defer Io.close(client);

        Io.send(client, "ping");
        buffer: [1500] u8;
        count, from, _ := Io.receive_from(server, buffer);
        Io.send_to(server, "pong", from);

        print("got % then ", string.{ count, buffer.data });
        count, _ = Io.receive(client, buffer);
        print("%\n", string.{ count, buffer.data });
    });
}
```

```text
got ping then pong
```

A datagram arrives whole or not at all, and it may be lost, repeated or reordered, so put a deadline on a wait for a reply. A receive of 0 bytes is an empty datagram. A datagram larger than the buffer gives `.TRUNCATED` with the first bytes and the sender, and the rest is lost. A connected socket hears only its peer and may return `.CONNECTION_REFUSED` when nobody listens there. A socket from `udp_bind` doesn't report that. `send_to` takes an address of the socket's family. Broadcast and multicast aren't supported.

## Ctrl+C

A server ends cleanly by asking for SIGINT and SIGTERM as a flag: `catch_interrupts()` installs the handler once, and `interrupted()` is true after either signal. Code then closes what it has open and returns, so `defer`s run and buffered output is written. `request_interrupt()` sets the flag by hand. Windows has no such signals, so there the flag only changes by hand. [Http](http-server.md)'s `serve` does this itself.

```jai
#import "Basic";
Io :: #import "Extensions/Io";

main :: () {
    Io.catch_interrupts();
    Io.io_run(() {
        Io.spawn(() {
            Io.sleep(10);
            Io.request_interrupt(); // a real server gets this from Ctrl+C
        });
        while !Io.interrupted() Io.sleep(5);
    });
    print("stopped\n");
}
```

```text
stopped
```

## Sockets and files

`connect_unix(path)` and `unix_listen(path, backlog, replace)` return the same `Tcp_Stream` and `Tcp_Listener`, the listen failing with `.ADDRESS_IN_USE` if the file exists unless `replace`, and closing never removes it. A connect to a listener whose backlog is full fails with `.CONNECTION_REFUSED` without waiting; Windows doesn't support Unix sockets here. `resolve_all(host, port)` resolves with `getaddrinfo` on helper threads (up to 8), returning up to 16 addresses with IPv6 and IPv4 alternating (RFC 8305), lookups of one name sharing a job, and `resolve` gives one, IPv4 preferred. `connect("host:port")` and `connect(host, port)` try the first address at once and the next after 250 ms or when an attempt fails, the first connection winning and the others closed, and if all fail you get the last error. `with_deadline` and `cancel` end the whole call. io_uring and Windows do file IO in the kernel, while epoll and kqueue can't tell when a regular file would block, so reads and writes over 32 KiB go to a file thread pool and shorter ones run inline.

A socket or file opened in one `io_run` works in a later one and on another thread. On Windows it serves one `io_run` at a time: while one has an operation out on it (an `accept` or a `read` that is still waiting), an operation on it from another fails with `.INVALID`. So give each thread its own listener (`reuse_port`), and read and write one connection from the same thread. Linux and macOS have no such limit.

## Backends and tuning

`JAI_IO_BACKEND=io_uring|epoll|kqueue|iocp|ioring` asks for a backend before `io_run`, an unknown name or one the system can't give stopping the program with the reason; unset, the best is chosen and `backend_reason()` says why it isn't io_uring (or ioring). `JAI_IO_FILE_THREADS` (4, at most 16, 0 for all inline) and `JAI_IO_FILE_INLINE` (32768 bytes) tune the file pool of epoll and kqueue, the module parameters `STACK_BYTES` (256 KiB), `POOL_LIMIT` (1024) and `TEMPORARY_BYTES` (2048) set fiber sizes, as in `#import "Extensions/Io"(STACK_BYTES = 64 * 1024)`, and `backend()`, `backend_name()`, `capabilities()` and `io_statistics()` report. Provided buffers, zero-copy send and a DNS timeout aren't supported.

## The engine

A fiber fills an `Op`, calls `engine_submit` and parks, and the engine completes it inline or later through `finish_op`, which wakes the fiber. Buffers and addresses belong to an operation until its completion arrives, even after a cancel. A missing feature is a fallback rather than an error, and deadlines are timers that cancel with `TIMED_OUT`. io_uring (Linux 6.1 or later, over [Io_Uring](io-uring.md)) is one ring per scheduler thread with one multishot accept per listener, falling back to epoll when denied (an old kernel, seccomp, `kernel.io_uring_disabled`) and saying so. epoll and kqueue (`engine_poll.jai`) try at once and queue on the descriptor after `EAGAIN`, epoll being edge-triggered and remembering per direction that the last try found nothing, so a keep-alive request costs no `epoll_ctl`. Windows uses a completion port per thread with overlapped socket and file calls, IoRing (Windows 11 22H2 and later) for files only, probed at start, and has no `SO_REUSEPORT`, so `reuse_port` shares the port without balancing. Helper threads wake the scheduler through a pipe, `eventfd`, `EVFILT_USER` or a completion packet. A thread that closes a handle another scheduler uses tells it through a pipe, and that scheduler cancels what waits on it (`close_elsewhere.jai`). Each kernel wait is bounded to the signed 32-bit millisecond range while the logical timer keeps its absolute deadline, and waits on channels and locks register deadlines in `sync.jai`'s `wait_on`, where the scheduler removes expired waiters before making them runnable, so a later handoff can't consume one.
