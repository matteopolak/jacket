# Io

`Extensions/Io` runs cooperative fibers on which IO reads like ordinary blocking calls: a wait suspends only its own fiber. It covers TCP, UDP, Unix sockets, files, name lookups, deadlines and cancellation, with channels and locks for the fibers, over io_uring or epoll on Linux, kqueue on macOS and completion ports on Windows. Use it for servers, clients and anything that waits on many things at once. The [HTTP](http-server.md) and [TLS](tls.md) modules run on it. It doesn't exist on wasm.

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

Everything that waits has to run on a fiber inside `io_run`, and returns its result with an `Io_Error`.

## Fibers

`io_run(proc)` returns when the root fiber does, canceling the others and waiting for them to finish. `spawn` starts a fiber, which gets a copy of the spawner's `context` with temporary storage of its own. Fibers never move between threads, and `io_run_threads(n, proc)` runs one scheduler on each of `n` threads; listen with `reuse_port = true` in each. If every fiber is waiting and nothing can ever wake one, the program prints a deadlock message and exits 1.

A fiber's stack is `STACK_BYTES` (256 KiB), and overflowing it ends the program with `fatal: fiber stack overflow`. Before a very long wait, `release_unused_stack()` gives the unused part back to the system.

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

## Readers and writers

A `Reader` and a `Writer` are small vtables, so you can add sources of your own, and `reader_of` and `writer_of` wrap files, TCP streams and pipes. A read of 0 means the end, `write` sends everything and `write_some` what it can, and there are `read_full`, `read_all`, `read_json`, and `read_file` and `write_file` for paths. `make_pipe()` returns two connected ends in memory, which is useful in tests.

A reader and writer over one TCP stream share the connection, so close only one. Every copy of a closed socket or file gives `.CLOSED`. Closing suspends the fiber until the system is done, unless you pass `now = true`, so if other fibers edit a list while you close its streams, walk a copy of it.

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

`open_stream_file(path)` opens a terminal, FIFO or `/dev/stdin` so that a fiber can wait for input without stalling the others. It is POSIX only, and nothing else should read the descriptor while it's open.

## Deadlines and cancellation

`with_deadline(ms, #code {...})` limits every IO call and `sleep` in its block, and when deadlines nest the earlier one wins. The block is a `#code` argument, so assign to variables declared before it and don't `return` inside. Channel, wait group, mutex and `Condition` waits also give `.TIMED_OUT` when their time runs out.

`cancel(fiber)` makes the fiber's current IO, and all its later IO, fail with `.CANCELED`. To clean up after a deadline or a cancel, run the cleanup in `with_grace(ms, #code {...})`, which gives it a limit of its own.

Two things catch people out. A `notify_one` or `notify_all` with no waiter is lost, so loop on your own state. And `lock` returns without the mutex on `.CANCELED` or `.TIMED_OUT`, so check its result before `unlock`; jailint warns if you ignore it.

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

A datagram arrives whole or not at all, and it may be lost, repeated or reordered, so put a deadline on a wait for a reply. One larger than your buffer gives `.TRUNCATED` with the first bytes, and the rest is lost. A connected socket hears only its peer and may return `.CONNECTION_REFUSED` when nobody listens there. Broadcast and multicast aren't supported.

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

## Sockets and names

`connect("host:port")` and `connect(host, port)` try every address of a host, IPv6 and IPv4, and take whichever connects first. A deadline or cancel covers the whole call. `resolve_all` and `resolve` look up names without connecting.

`connect_unix` and `unix_listen` return the same stream and listener types as TCP. The listen fails with `.ADDRESS_IN_USE` if the path exists, unless you pass `replace`, and closing doesn't remove the file. Unix sockets aren't supported on Windows.

A socket or file opened in one `io_run` also works in a later one and on another thread. On Windows, though, only one `io_run` at a time can have an operation waiting on it, and another gets `.INVALID`, so give each thread its own listener and read and write a connection from one thread.

## Backends and tuning

The best backend is chosen when `io_run` starts, and `backend_reason()` says why it isn't io_uring. io_uring needs Linux 6.1 or later and falls back to epoll where it is denied, as in many containers. On Windows, files use IoRing from Windows 11 22H2, and `reuse_port` shares a port without balancing it.

| Setting | Meaning | Default |
| --- | --- | --- |
| `JAI_IO_BACKEND` | `io_uring`, `epoll`, `kqueue`, `iocp` or `ioring`; the program stops if it can't have it | the best available |
| `JAI_IO_FILE_THREADS` | threads for file IO with epoll and kqueue, 0 for none, at most 16 | 4 |
| `JAI_IO_FILE_INLINE` | file reads and writes up to this many bytes skip those threads | 32768 |
| `STACK_BYTES` | stack size of a fiber | 256 KiB |
| `POOL_LIMIT`, `TEMPORARY_BYTES` | module parameters sizing the fibers | 1024, 2048 |

Set a module parameter on import, as in `#import "Extensions/Io"(STACK_BYTES = 64 * 1024)`. `backend_name()`, `capabilities()` and `io_statistics()` report what's in use.
