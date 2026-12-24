// The Io engine tests, shared by the test programs next to this directory. Every test runs on a
// fiber inside `io_run`, on whichever backend that scheduler has, so `backends.jai` can run all of
// them once per backend. Nothing here may depend on the machine's network beyond loopback.
#import "Basic";
#load "udp.jai";
#load "closed-handles.jai";
Io :: #import "Extensions/Io";
Atomics :: #import "Atomics";
Files :: #import "Extensions/File";

LOOPBACK :: "127.0.0.1:0";

now_ms :: () -> s64 {
    return to_milliseconds(current_time_monotonic());
}

pattern :: (index: int, round: int, position: int) -> u8 {
    return cast(u8) ((index * 31 + round * 7 + position) & 0xff);
}

// A connected pair on loopback: connect first (the kernel completes it from the backlog), then accept.
Pair :: struct {
    listener: Io.Tcp_Listener;
    client: Io.Tcp_Stream;
    server: Io.Tcp_Stream;
}

make_pair :: () -> Pair {
    pair: Pair;
    error: Io.Io_Error;

    pair.listener, error = Io.tcp_listen(LOOPBACK);
    assert(error == .NONE, "listen: %", error);

    address, address_error := Io.local_address(pair.listener);

    assert(address_error == .NONE && address.port != 0, "local_address");

    pair.client, error = Io.connect(address);
    assert(error == .NONE, "connect: %", error);

    pair.server, error = Io.accept(pair.listener);
    assert(error == .NONE, "accept: %", error);

    return pair;
}

close_pair :: (pair: Pair) {
    assert(Io.close(pair.client) == .NONE);
    assert(Io.close(pair.server) == .NONE);
    assert(Io.close(pair.listener) == .NONE);
}

// Waits for a fiber to report on a channel.
Report :: struct {
    channel: *Io.Channel(int);
}

// Addresses

test_addresses :: () {
    address, ok := Io.parse_address("127.0.0.1:8080");

    assert(ok && address.family == .IPV4 && address.port == 8080);
    assert(address.bytes[0] == 127 && address.bytes[3] == 1);
    assert(Io.address_to_string(address) == "127.0.0.1:8080");

    address, ok = Io.parse_address(":9");
    assert(ok && address.family == .IPV4 && address.port == 9 && address.bytes[0] == 0);

    address, ok = Io.parse_address("10.0.0.255");
    assert(ok && address.port == 0 && address.bytes[3] == 255);

    address, ok = Io.parse_address("[::1]:443");
    assert(ok && address.family == .IPV6 && address.port == 443);
    assert(address.bytes[15] == 1 && address.bytes[0] == 0);
    assert(Io.address_to_string(address) == "[::1]:443", "got %", Io.address_to_string(address));

    address, ok = Io.parse_address("[2001:db8:0:0:1::7]:80");
    assert(ok && address.bytes[0] == 0x20 && address.bytes[1] == 0x01 && address.bytes[15] == 7);
    assert(Io.address_to_string(address) == "[2001:db8::1:0:0:7]:80", "got %", Io.address_to_string(address));

    address, ok = Io.parse_address("::");
    assert(ok && address.family == .IPV6);
    assert(Io.address_to_string(address) == "[::]:0");

    address, ok = Io.parse_address("[::ffff:1.2.3.4]:5");
    assert(ok && address.bytes[10] == 0xff && address.bytes[11] == 0xff && address.bytes[12] == 1 && address.bytes[15] == 4);

    bad := string.["", "1.2.3", "1.2.3.4.5", "256.1.1.1", "1.2.3.4:", "1.2.3.4:99999", "[::1", "[::1]x", "1::2::3", ":::", "12345::", "1.2.3.4:5:6", "host"];
    for bad {
        _, valid := Io.parse_address(it);
        if it == "" continue; // the empty string is "any address"

        assert(!valid, "'%' should not parse", it);
    }
}

// TCP

Echo_Job :: struct {
    group: *Io.Wait_Group;
    conn: Io.Tcp_Stream;
}

echo_connection :: (job: Echo_Job) {
    defer Io.done(job.group);
    defer Io.close(job.conn);

    buffer: [2048] u8;

    while true {
        count, error := Io.read(job.conn, buffer);
        if error != .NONE || count == 0 return;

        _, write_error := Io.write(job.conn, ([] u8).{ count, buffer.data });
        if write_error != .NONE return;
    }
}

Echo_Server :: struct {
    listener: Io.Tcp_Listener;
    group: Io.Wait_Group;
    accepted: int;
}

echo_accept_loop :: (server: *Echo_Server) {
    while true {
        conn, error := Io.accept(server.listener);
        if error != .NONE break;

        server.accepted += 1;
        Io.add(*server.group);
        Io.spawn(echo_connection, Echo_Job.{ *server.group, conn });
    }
}

Echo_Client :: struct {
    port: u16;
    index: int;
    group: *Io.Wait_Group;
    failures: *int;
}

echo_client :: (client: Echo_Client) {
    defer Io.done(client.group);

    conn, error := Io.connect(Io.address_v4(127, 0, 0, 1, client.port));
    if error != .NONE {
        client.failures.* += 1;

        return;
    }

    defer Io.close(conn);

    sizes := int.[1, 7, 300, 2048, 5000];

    for size, round: sizes {
        message := NewArray(size, u8, false);

        defer free(message.data);

        for 0..size - 1 message[it] = pattern(client.index, round, it);

        written, write_error := Io.write(conn, message);
        if write_error != .NONE || written != size {
            client.failures.* += 1;

            return;
        }

        reply := NewArray(size, u8, false);

        defer free(reply.data);

        count, read_error := Io.read_full(conn, reply);
        if read_error != .NONE || count != size {
            client.failures.* += 1;

            return;
        }

        for 0..size - 1 {
            if reply[it] != message[it] {
                client.failures.* += 1;

                return;
            }
        }
    }
}

test_echo_many_clients :: () {
    CLIENTS :: 40;

    server: Echo_Server;
    error: Io.Io_Error;

    server.listener, error = Io.tcp_listen(LOOPBACK);
    assert(error == .NONE, "listen: %", error);

    address, _ := Io.local_address(server.listener);

    Io.spawn(echo_accept_loop, *server);

    clients: Io.Wait_Group;
    failures := 0;

    Io.add(*clients, CLIENTS);
    for 1..CLIENTS Io.spawn(echo_client, Echo_Client.{ address.port, it, *clients, *failures });

    assert(Io.wait(*clients) == .NONE);
    assert(failures == 0, "% clients failed", failures);
    assert(server.accepted == CLIENTS, "accepted %", server.accepted);

    // Closing the listener ends the accept loop; the handlers end as their clients hang up.
    assert(Io.close(server.listener) == .NONE);
    assert(Io.wait(*server.group) == .NONE);
}

// A transfer much larger than the socket buffers: both sides see partial reads and writes.
Sink :: struct {
    listener: Io.Tcp_Listener;
    received: int;
    sum: int;
    chunks: int;
    finished: bool;
}

sink_run :: (sink: *Sink) {
    conn, error := Io.accept(sink.listener);

    assert(error == .NONE, "accept: %", error);

    buffer: [4093] u8;

    while true {
        count, read_error := Io.read(conn, buffer);

        assert(read_error == .NONE, "sink read: %", read_error);
        if count == 0 break;

        for 0..count - 1 sink.sum += buffer[it];

        sink.received += count;
        sink.chunks += 1;

        // Reading slower than the writer writes makes it wait for room.
        if sink.chunks % 16 == 0 Io.yield();
    }

    sink.finished = true;

    Io.close(conn);
}

test_large_transfer :: () {
    TOTAL :: 600_000;

    sink: Sink;
    error: Io.Io_Error;

    sink.listener, error = Io.tcp_listen(LOOPBACK);
    assert(error == .NONE);

    address, _ := Io.local_address(sink.listener);

    Io.spawn(sink_run, *sink);

    conn, connect_error := Io.connect(address);

    assert(connect_error == .NONE);

    data := NewArray(TOTAL, u8, false);

    defer free(data.data);

    expected := 0;

    for 0..TOTAL - 1 {
        data[it] = pattern(3, 4, it);
        expected += data[it];
    }

    written, write_error := Io.write(conn, data);

    assert(write_error == .NONE && written == TOTAL, "wrote % of % (%)", written, TOTAL, write_error);

    // The sink sees the end of the stream once the sending side is shut down, then closes: the
    // client reads the end of the stream too.
    assert(Io.shutdown_write(conn) == .NONE);

    buffer: [16] u8;
    count, read_error := Io.read(conn, buffer);

    assert(read_error == .NONE && count == 0, "expected the end of the stream, got % (%)", count, read_error);

    assert(sink.finished && sink.received == TOTAL, "sink got %", sink.received);
    assert(sink.sum == expected, "checksum");
    assert(sink.chunks > 10, "the transfer arrived in % pieces", sink.chunks);

    Io.close(conn);
    Io.close(sink.listener);
}

test_end_of_stream :: () {
    pair := make_pair();

    _, error := Io.write(pair.server, "bye");

    assert(error == .NONE);
    assert(Io.close(pair.server) == .NONE);

    buffer: [16] u8;

    // The data first, then the end, and the end stays the end.
    count, read_error := Io.read(pair.client, buffer);

    assert(read_error == .NONE && count == 3 && buffer[0] == #char "b" && buffer[2] == #char "e");

    for 1..3 {
        count, read_error = Io.read(pair.client, buffer);
        assert(read_error == .NONE && count == 0, "end of stream: % %", count, read_error);
    }

    count, read_error = Io.read_full(pair.client, buffer);
    assert(count == 0 && read_error == .END_OF_FILE, "read_full at the end gave % %", count, read_error);

    // An empty read does nothing, even at the end.
    count, read_error = Io.read(pair.client, .[]);
    assert(count == 0 && read_error == .NONE);

    // Writing to a peer that went away fails with a broken pipe or a reset (Windows reports an
    // aborted connection), never hangs or kills the process.
    failed := false;

    for 1..50 {
        _, write_error := Io.write(pair.client, "still there?");
        if write_error != .NONE {
            assert(write_error == .BROKEN_PIPE || write_error == .CONNECTION_RESET || write_error == .CONNECTION_ABORTED, "write failed with %", write_error);
            failed = true;

            break;
        }

        Io.sleep(2);
    }

    assert(failed, "writing to a closed peer never failed");

    Io.close(pair.client);
    Io.close(pair.listener);
}

test_connection_reset :: () {
    pair := make_pair();

    // Closing a socket that still has unread data resets the connection.
    _, error := Io.write(pair.client, "unread");

    assert(error == .NONE);

    Io.sleep(20);
    Io.close(pair.server);

    buffer: [16] u8;
    count, read_error := Io.read(pair.client, buffer);

    assert(read_error == .CONNECTION_RESET || read_error == .BROKEN_PIPE || read_error == .CONNECTION_ABORTED, "read after a reset gave % % (code %)", count, read_error, Io.last_platform_code());
    assert(count == 0);
    assert(Io.last_platform_code() != 0);

    Io.close(pair.client);
    Io.close(pair.listener);
}

test_connection_refused :: () {
    // A port nothing listens on, but still in use: the listener is closed while an accepted connection keeps
    // the port busy, so the kernel cannot hand it to another program before the connect below.
    // (A socket that is bound but never listens does not do: macOS drops the connect instead of refusing it.)
    pair := make_pair();
    address, _ := Io.local_address(pair.listener);

    assert(Io.close(pair.listener) == .NONE);

    unopened, connect_error := Io.connect(address);

    assert(connect_error == .CONNECTION_REFUSED, "connect to a closed port gave %", connect_error);

    // The stream of a failed connect moves nothing through its reader and writer, and there is nothing to close.
    buffer: [4] u8;
    reader := Io.reader_of(unopened);
    writer := Io.writer_of(unopened);
    _, read_error := Io.read(reader, buffer);
    _, write_error := Io.write(writer, "x");

    assert(read_error == .CLOSED && write_error == .CLOSED, "% %", read_error, write_error);
    assert(Io.close(reader) == .NONE && Io.close(writer) == .NONE);

    // A refused attempt leaves nothing behind: a new listener and connection on the same scheduler work.
    Io.close(pair.client);
    Io.close(pair.server);

    again := make_pair();

    close_pair(again);
}

test_address_in_use :: () {
    first, error := Io.tcp_listen(LOOPBACK);

    assert(error == .NONE);

    address, _ := Io.local_address(first);

    _, second_error := Io.tcp_listen(address);

    assert(second_error == .ADDRESS_IN_USE, "second listen gave %", second_error);

    Io.close(first);
}

test_local_and_peer_address :: () {
    pair := make_pair();

    server_address, error := Io.local_address(pair.server);

    assert(error == .NONE);

    peer, peer_error := Io.peer_address(pair.client);

    assert(peer_error == .NONE && peer.port == server_address.port);
    assert(peer.bytes[0] == 127 && peer.bytes[3] == 1);

    client_address, _ := Io.local_address(pair.client);
    seen, _ := Io.peer_address(pair.server);

    assert(seen.port == client_address.port);

    close_pair(pair);
}

Waiter_Job :: struct {
    stream: Io.Tcp_Stream;
    result: *Io.Io_Error;
    count: *int;
    group: *Io.Wait_Group;
}

blocked_reader :: (job: Waiter_Job) {
    defer Io.done(job.group);

    buffer: [8] u8;
    job.count.*, job.result.* = Io.read(job.stream, buffer);
}

// Closing a stream wakes the fibers waiting on it.
test_close_wakes_waiters :: () {
    pair := make_pair();

    group: Io.Wait_Group;
    result: Io.Io_Error;
    count := -1;

    Io.add(*group);
    Io.spawn(blocked_reader, Waiter_Job.{ pair.client, *result, *count, *group });
    Io.sleep(10);

    assert(count == -1, "the reader should still be waiting");

    assert(Io.close(pair.client) == .NONE);
    assert(Io.wait(*group) == .NONE);
    assert(result == .CLOSED, "closed under a reader gave %", result);

    Io.close(pair.server);
    Io.close(pair.listener);
}

test_resolve :: () {
    address, error := Io.resolve("127.0.0.1", 99);

    assert(error == .NONE && address.port == 99 && address.bytes[0] == 127);

    // Nor is a name cut at a zero byte.
    _, cut_error := Io.resolve_all("localhost\0.example", 1);

    assert(cut_error == .INVALID, "a host with a zero byte gave %", cut_error);

    // A name goes through the system resolver on a helper thread.
    address, error = Io.resolve("localhost", 4242);
    assert(error == .NONE && address.port == 4242, "localhost: %", error);
    assert(address.family == .IPV4 || address.family == .IPV6);

    listener, listen_error := Io.tcp_listen(LOOPBACK);

    assert(listen_error == .NONE);

    bound, _ := Io.local_address(listener);
    connection_text := tprint("localhost:%", bound.port);

    conn, connect_error := Io.connect(connection_text);

    assert(connect_error == .NONE, "connect to '%': %", connection_text, connect_error);

    accepted, accept_error := Io.accept(listener);

    assert(accept_error == .NONE);

    Io.close(conn);
    Io.close(accepted);
    Io.close(listener);

    // Several lookups at once, from several fibers.
    group: Io.Wait_Group;
    failures := 0;

    Io.add(*group, 6);
    for 1..6 Io.spawn(lookup_fiber, Lookup_Job.{ *group, *failures });

    Io.wait(*group);
    assert(failures == 0);
}

Lookup_Job :: struct {
    group: *Io.Wait_Group;
    failures: *int;
}

lookup_fiber :: (job: Lookup_Job) {
    defer Io.done(job.group);

    address, error := Io.resolve("localhost", 7);
    if error != .NONE || address.port != 7 job.failures.* += 1;
}

// Fibers that ask for the same name while a lookup is under way share it.
test_resolve_coalesces :: () {
    FIBERS :: 50;

    // A helper can answer before the next fiber asks (often, on a busy machine), so how many fibers
    // share a job varies from run to run, and now and then none do. Sharing that never happens in
    // ten rounds is the failure.
    shared := false;

    for 1..10 {
        group: Io.Wait_Group;
        failures := 0;

        before := Io.io_statistics().resolver_jobs;

        Io.add(*group, FIBERS);
        for 1..FIBERS Io.spawn(lookup_fiber, Lookup_Job.{ *group, *failures });

        Io.wait(*group);
        assert(failures == 0, "% of % lookups failed", failures, FIBERS);

        statistics := Io.io_statistics();
        after := statistics.resolver_jobs;
        helpers := statistics.resolver_helpers;

        assert(helpers >= 1 && helpers <= 8, "% helpers", helpers);

        if after - before < FIBERS {
            shared = true;

            break;
        }
    }

    assert(shared, "no lookup was shared in ten rounds of % fibers", FIBERS);
}

Shared_Lookup :: struct {
    group: *Io.Wait_Group;
    result: *Io.Io_Error;
    port: u16;
    port_seen: *u16;
}

shared_lookup_fiber :: (job: Shared_Lookup) {
    defer Io.done(job.group);

    address: Io.Address;

    address, job.result.* = Io.resolve("localhost", job.port);
    job.port_seen.* = address.port;
}

// One of several fibers waiting on the same lookup is canceled: it alone gives up, the others get
// the answer, each with its own port.
test_cancel_shared_lookup :: () {
    WAITERS :: 5;

    canceled_once := false;

    for 1..50 {
        group: Io.Wait_Group;
        results: [WAITERS] Io.Io_Error;
        ports: [WAITERS] u16;
        handles: [WAITERS] Io.Fiber_Handle;

        Io.add(*group, WAITERS);

        for 0..WAITERS - 1 {
            handles[it] = Io.spawn(shared_lookup_fiber, Shared_Lookup.{ *group, *results[it], cast(u16) (100 + it), *ports[it] });
        }

        // Let them all start and wait.
        Io.yield();
        Io.cancel(handles[2]);
        Io.wait(*group);

        for 0..WAITERS - 1 {
            if it == 2 {
                // The answer may beat the cancel.
                assert(results[it] == .CANCELED || results[it] == .NONE, "canceled waiter gave %", results[it]);

                if results[it] == .CANCELED canceled_once = true;
            } else {
                assert(results[it] == .NONE, "waiter % gave %", it, results[it]);
                assert(ports[it] == 100 + it, "waiter % got port %", it, ports[it]);
            }
        }

        if canceled_once break;
    }

    assert(canceled_once, "no waiter was canceled in fifty tries");

    // The shared job is still collected and freed, and lookups go on working.
    Io.sleep(30);

    address, error := Io.resolve("localhost", 9);

    assert(error == .NONE && address.port == 9, "resolve after a canceled shared lookup: %", error);
}

NAME_VARIANTS :: string.["localhost", "LOCALHOST", "Localhost", "localHost", "locAlhost", "localhosT", "LocalHost", "lOcalhost", "loCalhost", "locaLhost"];

Variant_Lookup :: struct {
    group: *Io.Wait_Group;
    name: string;
    failures: *int;
}

variant_fiber :: (job: Variant_Lookup) {
    defer Io.done(job.group);

    _, error := Io.resolve(job.name, 3);
    if error != .NONE job.failures.* += 1;
}

// Distinct names are distinct jobs, and the helpers that serve them stay within the limit and are
// all joined when `io_run` ends. Whether helpers actually grow depends on how slow the resolver
// is, which a test cannot control, so only the bookkeeping is checked.
test_resolver_helpers_bounded :: () {
    group: Io.Wait_Group;
    failures := 0;

    before := Io.io_statistics().resolver_jobs;

    Io.add(*group, NAME_VARIANTS.count * 3);

    for 1..3 {
        for NAME_VARIANTS Io.spawn(variant_fiber, Variant_Lookup.{ *group, it, *failures });
    }

    Io.wait(*group);

    statistics := Io.io_statistics();
    jobs := statistics.resolver_jobs;
    helpers := statistics.resolver_helpers;

    assert(jobs - before >= 1 && jobs - before <= NAME_VARIANTS.count * 3, "% jobs", jobs - before);
    assert(helpers >= 1 && helpers <= 8, "% helpers", helpers);
}

// Time: sleeps, deadlines, cancellation

test_sleep_uses_the_engine :: () {
    started := now_ms();

    assert(Io.sleep(40) == .NONE);

    elapsed := now_ms() - started;

    assert(elapsed >= 38 && elapsed < 1500, "slept % ms", elapsed);

    // Sleeping fibers and fibers waiting for IO share a thread.
    pair := make_pair();

    group: Io.Wait_Group;
    result: Io.Io_Error;
    count := 0;

    Io.add(*group);
    Io.spawn(blocked_reader, Waiter_Job.{ pair.client, *result, *count, *group });

    started = now_ms();
    Io.sleep(30);
    elapsed = now_ms() - started;
    assert(elapsed >= 28 && elapsed < 1500, "slept % ms next to a waiting reader", elapsed);

    Io.write(pair.server, "x");
    Io.wait(*group);
    assert(result == .NONE && count == 1);

    close_pair(pair);
}

test_read_deadline :: () {
    pair := make_pair();
    buffer: [16] u8;

    started := now_ms();
    count: s64;
    error: Io.Io_Error;

    Io.with_deadline(60, #code {
        count, error = Io.read(pair.client, buffer);
    });

    elapsed := now_ms() - started;

    assert(error == .TIMED_OUT && count == 0, "read gave % %", count, error);
    assert(elapsed >= 55 && elapsed < 1500, "timed out after % ms", elapsed);

    // The deadline ended that call only: the connection is fine, and a later read gets the data.
    assert(!Io.is_canceled());
    Io.write(pair.server, "later");

    count, error = Io.read(pair.client, buffer);
    assert(error == .NONE && count == 5, "read after a timeout gave % %", count, error);

    close_pair(pair);
}

test_deadline_nesting :: () {
    pair := make_pair();
    buffer: [16] u8;

    count: s64;
    error: Io.Io_Error;
    started := now_ms();

    Io.with_deadline(5000, #code {
        Io.with_deadline(50, #code {
            count, error = Io.read(pair.client, buffer);
        });

        assert(error == .TIMED_OUT);
        assert(now_ms() - started < 1500, "the inner deadline was ignored");

        // The outer deadline is back in force: a short wait for data that arrives is fine.
        Io.spawn((stream: Io.Tcp_Stream) {
            Io.sleep(20);
            Io.write(stream, "ok");
        }, pair.server);
        count, error = Io.read(pair.client, buffer);
        assert(error == .NONE && count == 2, "outer: % %", count, error);
    });

    // Outside every block there is no deadline: waiting 80 ms for data works.
    Io.spawn((stream: Io.Tcp_Stream) {
        Io.sleep(80);
        Io.write(stream, "late");
    }, pair.server);
    count, error = Io.read(pair.client, buffer);
    assert(error == .NONE && count == 4, "no deadline: % %", count, error);

    // A deadline that has passed fails the call before it starts, even with data waiting.
    Io.write(pair.server, "ready");
    Io.sleep(10);

    Io.with_deadline(0, #code {
        count, error = Io.read(pair.client, buffer);
    });

    assert(error == .TIMED_OUT, "expired deadline gave %", error);

    count, error = Io.read(pair.client, buffer);
    assert(error == .NONE && count == 5);

    close_pair(pair);
}

test_deadline_sleep_and_accept :: () {
    started := now_ms();
    error: Io.Io_Error;

    Io.with_deadline(30, #code {
        error = Io.sleep(5000);
    });

    assert(error == .TIMED_OUT, "sleep under a deadline gave %", error);
    assert(now_ms() - started < 1500);

    listener, listen_error := Io.tcp_listen(LOOPBACK);

    assert(listen_error == .NONE);

    started = now_ms();

    Io.with_deadline(40, #code {
        _, error = Io.accept(listener);
    });

    assert(error == .TIMED_OUT, "accept under a deadline gave %", error);
    assert(now_ms() - started >= 35 && now_ms() - started < 1500);

    // The listener still works afterwards.
    address, _ := Io.local_address(listener);
    conn, connect_error := Io.connect(address);

    assert(connect_error == .NONE);

    accepted, accept_error := Io.accept(listener);

    assert(accept_error == .NONE);

    Io.close(conn);
    Io.close(accepted);
    Io.close(listener);
}

Cancel_Job :: struct {
    listener: Io.Tcp_Listener;
    stream: Io.Tcp_Stream;
    result: *Io.Io_Error;
    count: *int;
    after: *Io.Io_Error;
    group: *Io.Wait_Group;
}

accept_until_canceled :: (job: Cancel_Job) {
    defer Io.done(job.group);

    _, job.result.* = Io.accept(job.listener);

    // Cancellation is sticky: later IO fails the same way, but a close still works.
    buffer: [4] u8;

    _, job.after.* = Io.read(job.stream, buffer);
}

read_until_canceled :: (job: Cancel_Job) {
    defer Io.done(job.group);

    buffer: [4] u8;
    job.count.*, job.result.* = Io.read(job.stream, buffer);

    job.after.* = Io.close(job.stream);
}

test_cancel_accept :: () {
    pair := make_pair();

    group: Io.Wait_Group;
    result, after: Io.Io_Error;
    count := 0;

    Io.add(*group);
    handle := Io.spawn(accept_until_canceled, Cancel_Job.{ pair.listener, pair.client, *result, *count, *after, *group });

    Io.sleep(10);
    assert(result == .NONE, "still waiting");

    started := now_ms();

    Io.cancel(handle);
    Io.wait(*group);

    assert(result == .CANCELED, "accept after cancel gave %", result);
    assert(after == .CANCELED, "read after cancel gave %", after);
    assert(now_ms() - started < 1000, "cancel took % ms", now_ms() - started);

    close_pair(pair);
}

test_cancel_read :: () {
    pair := make_pair();

    group: Io.Wait_Group;
    result, after: Io.Io_Error;
    count := 7;

    Io.add(*group);
    handle := Io.spawn(read_until_canceled, Cancel_Job.{ pair.listener, pair.client, *result, *count, *after, *group });

    Io.sleep(10);
    Io.cancel(handle);
    Io.wait(*group);

    assert(result == .CANCELED && count == 0, "read after cancel gave % %", count, result);
    assert(after == .NONE, "close in a canceled fiber gave %", after);

    Io.close(pair.server);
    Io.close(pair.listener);
}

// More than the kernel will buffer for a peer that never reads (Linux loopback takes about 10 MB).
UNREAD_BYTES :: 64 * 1024 * 1024;

Writer_Job :: struct {
    stream: Io.Tcp_Stream;
    written: *int;
    result: *Io.Io_Error;
    group: *Io.Wait_Group;
}

write_until_canceled :: (job: Writer_Job) {
    defer Io.done(job.group);

    data := NewArray(UNREAD_BYTES, u8, false);
    defer free(data.data);

    job.written.*, job.result.* = Io.write(job.stream, data);
}

// A write to a peer that never reads blocks once the buffers are full; cancel ends it and reports
// how much went out.
test_cancel_write :: () {
    pair := make_pair();

    group: Io.Wait_Group;
    written := -1;
    result: Io.Io_Error;

    Io.add(*group);
    handle := Io.spawn(write_until_canceled, Writer_Job.{ pair.client, *written, *result, *group });

    Io.sleep(50);
    assert(written == -1, "the write cannot have finished");

    Io.cancel(handle);
    Io.wait(*group);

    assert(result == .CANCELED, "write after cancel gave %", result);
    assert(written > 0 && written < UNREAD_BYTES, "wrote %", written);

    // The bytes that did go out arrive intact.
    total := 0;
    buffer: [65536] u8;

    while total < written {
        count, error := Io.read(pair.server, buffer);
        assert(error == .NONE && count > 0, "reading what was sent: % %", count, error);

        total += count;
    }

    assert(total == written);

    close_pair(pair);
}

Resolve_Cancel :: struct {
    result: *Io.Io_Error;
    group: *Io.Wait_Group;
}

resolving_fiber :: (job: Resolve_Cancel) {
    defer Io.done(job.group);

    _, job.result.* = Io.resolve("localhost", 1);
}

// Starts a lookup in another fiber and cancels it once that fiber waits, and returns what the
// lookup gave. A helper thread can answer before the cancel lands (on a busy machine), and then
// the lookup succeeds instead, so either result is fine here.
cancel_a_lookup :: () -> Io.Io_Error {
    group: Io.Wait_Group;
    result := Io.Io_Error.NONE;

    Io.add(*group);
    handle := Io.spawn(resolving_fiber, Resolve_Cancel.{ *result, *group });

    Io.yield();
    Io.cancel(handle);
    Io.wait(*group);

    assert(result == .CANCELED || result == .NONE, "resolve after cancel gave %", result);

    return result;
}

// A fiber that waits for a name lookup stops waiting when it is canceled; the lookup's own answer
// arrives later and is dropped.
test_cancel_resolve :: () {
    // Quick answers can beat the cancel (often, on a busy machine), but not fifty times in a row.
    canceled := false;

    for 1..50 {
        if cancel_a_lookup() == .CANCELED {
            canceled = true;

            break;
        }
    }

    assert(canceled, "no lookup was canceled in fifty tries");

    // Let the abandoned answer arrive, then check lookups still work.
    Io.sleep(30);

    address, error := Io.resolve("localhost", 5);

    assert(error == .NONE && address.port == 5, "resolve after an abandoned lookup: %", error);

    Io.with_deadline(0, #code {
        _, error = Io.resolve("localhost", 5);
    });

    assert(error == .TIMED_OUT, "resolve past the deadline gave %", error);
}

// A scheduler that ends right after a lookup was given up: it waits for the helper's answer before
// it releases the engine, so the late answer cannot touch freed memory.
test_run_ends_with_lookup_under_way :: () {
    cancel_a_lookup();
}

acceptor_started: bool;
acceptor_finished: bool;

parked_acceptor :: (listener: Io.Tcp_Listener) {
    acceptor_started = true;
    Io.accept(listener);
    acceptor_finished = true;
}

// `io_run` returns even when fibers are still blocked in IO: the root fiber just returns here, and
// `run_group` checks afterwards that the blocked accept was canceled and ended.
test_run_ends_blocked_fibers :: () {
    listener, error := Io.tcp_listen(LOOPBACK);

    assert(error == .NONE);

    acceptor_started = false;
    acceptor_finished = false;
    Io.spawn(parked_acceptor, listener);

    while !acceptor_started Io.yield();
}

// Accept: connections that arrive while nobody accepts, several acceptors, closing with some queued

Acceptor_Job :: struct {
    listener: Io.Tcp_Listener;
    group: *Io.Wait_Group;
    accepted: *int;
}

counting_acceptor :: (job: Acceptor_Job) {
    defer Io.done(job.group);

    while true {
        conn, error := Io.accept(job.listener);
        if error != .NONE return;

        job.accepted.* += 1;
        Io.close(conn);
    }
}

// Connections an engine took from the backlog ahead of `accept` stay with the listener when the
// `io_run` that took them ends: the next one accepts them, and closing the listener closes them.
Across_Runs :: struct {
    listener: Io.Tcp_Listener;
    clients: [2] Io.Tcp_Stream;
}

accept_one_of_two :: (runs: *Across_Runs) {
    thread: Thread;

    thread_init(*thread, (thread: *Thread) -> s64 {
        Io.io_run((runs: *Across_Runs) {
            address, _ := Io.local_address(runs.listener);

            for *runs.clients {
                error: Io.Io_Error;
                it.*, error = Io.connect(address);
                assert(error == .NONE, "connect: %", error);
                Io.write(it.*, tprint("%", it_index));
            }

            Io.sleep(50);

            server, error := Io.accept(runs.listener);

            assert(error == .NONE, "accept: %", error);
            Io.close(server);
        }, cast(*Across_Runs) thread.data);

        return 0;
    });

    thread.data = runs;

    thread_start(*thread);
    assert(thread_is_done(*thread, -1));
    thread_deinit(*thread);
}

test_accept_across_runs :: () {
    runs: Across_Runs;
    error: Io.Io_Error;

    runs.listener, error = Io.tcp_listen(LOOPBACK);
    assert(error == .NONE);
    accept_one_of_two(*runs);

    server: Io.Tcp_Stream;
    accept_error: Io.Io_Error;

    Io.with_deadline(5000, #code {
        server, accept_error = Io.accept(runs.listener);
    });

    assert(accept_error == .NONE, "the second connection was lost: %", accept_error);

    buffer: [8] u8;
    count, read_error := Io.read(server, buffer);

    assert(read_error == .NONE && count == 1 && buffer[0] == #char "1", "% %", count, read_error);
    Io.close(server);
    Io.close(runs.listener);
    for runs.clients Io.close(it);

    // Closed with a connection still waiting: its client hears of it.
    runs.listener, error = Io.tcp_listen(LOOPBACK);
    assert(error == .NONE);
    accept_one_of_two(*runs);
    Io.close(runs.listener);

    Io.with_deadline(5000, #code {
        count, read_error = Io.read(runs.clients[1], buffer);
    });

    assert(count == 0 && read_error != .TIMED_OUT, "the waiting connection was left open: % %", count, read_error);
    for runs.clients Io.close(it);
}

// A thread that already waits in `accept` hears of a connection that another thread's `io_run`
// accepted ahead and left behind when it ended.
Between_Threads :: struct {
    listener: Io.Tcp_Listener;
    clients: [2] Io.Tcp_Stream;
    queued: u32;
    waiting: u32;
    error: Io.Io_Error;
}

test_accept_left_by_another_thread :: () {
    shared: Between_Threads;
    error: Io.Io_Error;

    shared.listener, error = Io.tcp_listen(LOOPBACK);
    assert(error == .NONE);

    leaver, waiter: Thread;

    thread_init(*leaver, (thread: *Thread) -> s64 {
        Io.io_run((shared: *Between_Threads) {
            address, _ := Io.local_address(shared.listener);

            for *shared.clients {
                error: Io.Io_Error;
                it.*, error = Io.connect(address);
                assert(error == .NONE, "connect: %", error);
            }

            Io.sleep(50);

            // Takes one connection, and on io_uring the other ahead of the next `accept`.
            server, error := Io.accept(shared.listener);

            assert(error == .NONE, "accept: %", error);
            Io.close(server);
            Atomics.atomic_write(*shared.queued, 1);

            while Atomics.atomic_read(*shared.waiting) == 0 Io.sleep(2);

            Io.sleep(50);
        }, cast(*Between_Threads) thread.data);

        return 0;
    });

    thread_init(*waiter, (thread: *Thread) -> s64 {
        Io.io_run((shared: *Between_Threads) {
            server: Io.Tcp_Stream;

            Atomics.atomic_write(*shared.waiting, 1);

            Io.with_deadline(5000, #code {
                server, shared.error = Io.accept(shared.listener);
            });

            if shared.error == .NONE Io.close(server);
        }, cast(*Between_Threads) thread.data);

        return 0;
    });

    leaver.data = *shared;
    waiter.data = *shared;

    thread_start(*leaver);

    while Atomics.atomic_read(*shared.queued) == 0 Io.sleep(2);

    thread_start(*waiter);
    assert(thread_is_done(*leaver, -1));
    assert(thread_is_done(*waiter, -1));
    thread_deinit(*leaver);
    thread_deinit(*waiter);

    assert(shared.error == .NONE, "the waiting thread was not told: %", shared.error);
    for shared.clients Io.close(it);

    Io.close(shared.listener);
}

// Sockets opened in one `io_run` work in a later one, on another thread.
test_streams_across_runs :: () {
    pair: Across_Runs;
    error: Io.Io_Error;

    pair.listener, error = Io.tcp_listen(LOOPBACK);
    assert(error == .NONE);

    thread: Thread;

    thread_init(*thread, (thread: *Thread) -> s64 {
        Io.io_run((pair: *Across_Runs) {
            address, _ := Io.local_address(pair.listener);
            error: Io.Io_Error;

            pair.clients[0], error = Io.connect(address);
            assert(error == .NONE, "connect: %", error);
            pair.clients[1], error = Io.accept(pair.listener);
            assert(error == .NONE, "accept: %", error);
        }, cast(*Across_Runs) thread.data);

        return 0;
    });

    thread.data = *pair;

    thread_start(*thread);
    assert(thread_is_done(*thread, -1));
    thread_deinit(*thread);

    buffer: [8] u8;
    count: s64;

    Io.with_deadline(5000, #code {
        Io.write(pair.clients[0], "moved");
        count, error = Io.read(pair.clients[1], buffer);
    });

    assert(error == .NONE && string.{ count, buffer.data } == "moved", "% %", count, error);
    for pair.clients Io.close(it);

    Io.close(pair.listener);
}

test_accept_backlog :: () {
    listener, error := Io.tcp_listen(LOOPBACK);

    assert(error == .NONE);

    address, _ := Io.local_address(listener);

    // More connections than the engine queues ahead of time (io_uring), accepted one at a time.
    // That needs a listen backlog above 128, which Linux grants; macOS caps every backlog at 128
    // (kern.ipc.somaxconn) and has no such queue, so it checks fewer.
    #if OS == .LINUX COUNT :: 300;
    else COUNT :: 100;
    clients: [COUNT] Io.Tcp_Stream;

    for 0..COUNT - 1 {
        clients[it], error = Io.connect(address);
        assert(error == .NONE, "connect %: %", it, error);

        // The client names itself: the kernel completes handshakes in its own order when it is busy,
        // so the order of the accepted sockets is not the order of the connects.
        name: u8 = cast(u8) (it & 255);

        Io.write(clients[it], ([] u8).{ 1, *name });
    }

    // Everything is accepted once, each socket is connected to its client.
    for 0..COUNT - 1 {
        conn, accept_error := Io.accept(listener);

        assert(accept_error == .NONE, "accept %: %", it, accept_error);

        byte: [1] u8;
        taken, take_error := Io.read(conn, byte);

        assert(take_error == .NONE && taken == 1, "name %: % %", it, taken, take_error);

        Io.write(conn, byte);
        Io.close(conn);
    }

    for 0..COUNT - 1 {
        reply: [1] u8;
        count, read_error := Io.read(clients[it], reply);

        assert(read_error == .NONE && count == 1 && reply[0] == cast(u8) (it & 255), "client % read % % %", it, count, read_error, reply[0]);

        Io.close(clients[it]);
    }

    // A pause with nothing queued, then more.
    for 1..3 {
        client, connect_error := Io.connect(address);

        assert(connect_error == .NONE);

        conn, accept_error := Io.accept(listener);

        assert(accept_error == .NONE);

        Io.sleep(2);
        Io.close(client);
        Io.close(conn);
    }

    assert(Io.close(listener) == .NONE);
}

Burst_Job :: struct {
    address: Io.Address;
    group: *Io.Wait_Group;
    failed: *int;
    diagnostics: *Burst_Diagnostics;
}

// Failure evidence only; these tests run cooperatively on one scheduler thread.
Burst_Error :: struct {
    count: int;
    first_error: Io.Io_Error;
    first_platform_code: s32;
}

Burst_Diagnostics :: struct {
    accepted: int;
    handlers_finished: int;
    connect: Burst_Error;
    client_write: Burst_Error;
    client_read: Burst_Error;
    accept: Burst_Error;
    server_read: Burst_Error;
    server_write: Burst_Error;
}

burst_record_error :: (record: *Burst_Error, error: Io.Io_Error, platform_code: s32) {
    if record.count == 0 {
        record.first_error = error;
        record.first_platform_code = platform_code;
    }

    record.count += 1;
}

Burst_Handler :: struct {
    conn: Io.Tcp_Stream;
    diagnostics: *Burst_Diagnostics;
}

burst_handler :: (job: Burst_Handler) {
    conn := job.conn;
    diagnostics := job.diagnostics;

    defer Io.close(conn);
    defer diagnostics.handlers_finished += 1;

    byte: [1] u8;
    count, error := Io.read(conn, byte);

    if error != .NONE || count != 1 {
        burst_record_error(*diagnostics.server_read, error, Io.last_platform_code());
    } else {
        written, write_error := Io.write(conn, byte);
        if write_error != .NONE || written != 1 burst_record_error(*diagnostics.server_write, write_error, Io.last_platform_code());

        // The client closes first, so the TIME_WAIT that follows is on its side, where the kernel
        // reuses the port for the next connect. When the server closes first, the stress runs
        // (a dozen of these programs, thousands of connections each) fill the ephemeral port range
        // with server-side TIME_WAIT entries a new connection from the same port cannot get past,
        // and connects time out.
        Io.read(conn, byte);
    }
}

// One byte to the server and back; a connection the server never accepts times out.
burst_client :: (job: Burst_Job) {
    defer Io.done(job.group);

    client, error := Io.connect(job.address);

    if error != .NONE {
        burst_record_error(*job.diagnostics.connect, error, Io.last_platform_code());
        job.failed.* += 1;

        return;
    }

    defer Io.close(client);

    byte: [1] u8 = .[7];
    count: s64;
    read_error: Io.Io_Error;

    // Generous: a connection the server lost would wait forever, while a busy machine (the stress
    // runs start a dozen of these programs at once) can take seconds to get to one.
    Io.with_deadline(30_000, #code {
        written, write_error := Io.write(client, byte);
        if write_error != .NONE || written != 1 burst_record_error(*job.diagnostics.client_write, write_error, Io.last_platform_code());
        count, read_error = Io.read(client, byte);
        if read_error != .NONE || count != 1 burst_record_error(*job.diagnostics.client_read, read_error, Io.last_platform_code());
    });

    if read_error != .NONE || count != 1 job.failed.* += 1;
}

Burst_Server :: struct {
    listener: Io.Tcp_Listener;
    group: *Io.Wait_Group;
    diagnostics: *Burst_Diagnostics;
}

burst_acceptor :: (server: Burst_Server) {
    defer Io.done(server.group);

    while true {
        conn, error := Io.accept(server.listener);

        if error != .NONE {
            burst_record_error(*server.diagnostics.accept, error, Io.last_platform_code());
            return;
        }

        server.diagnostics.accepted += 1;
        Io.spawn(burst_handler, Burst_Handler.{ conn, server.diagnostics });

        // Slower than the burst.
        for 1..20 Io.yield();
    }
}

// Bursts of connections arrive faster than the acceptor takes them, so the engine's queue of
// accepted sockets fills up (io_uring ends its accept request when 128 are queued) and the acceptor
// runs while the request is still being ended: it has to take the queued sockets, not wait for new
// ones. How the acceptor and the burst interleave varies from round to round.
test_accept_bursts :: () {
    listener, error := Io.tcp_listen(LOOPBACK);

    assert(error == .NONE);

    address, _ := Io.local_address(listener);

    // Every connection uses an ephemeral port that stays in TIME_WAIT for a minute (macOS: 15 s of
    // a 16k range), and the stress runs start a dozen of these programs: the rounds are few so
    // that they do not use up the range. A burst the kernel's backlog cannot hold is retried by
    // the client with a growing delay, so each round must also stay small enough to be served
    // within the clients' deadline on a busy machine.
    #if OS == .LINUX {
        COUNT :: 200;
        ROUNDS :: 3;
    } else {
        COUNT :: 100;
        ROUNDS :: 2;
    }

    acceptor_group: Io.Wait_Group;
    diagnostics: Burst_Diagnostics;

    Io.add(*acceptor_group);
    Io.spawn(burst_acceptor, Burst_Server.{ listener, *acceptor_group, *diagnostics });

    failed := 0;

    for 1..ROUNDS {
        started := now_ms();
        group: Io.Wait_Group;

        Io.add(*group, COUNT);

        for 1..COUNT Io.spawn(burst_client, Burst_Job.{ address, *group, *failed, *diagnostics });

        Io.wait(*group);

        if failed != 0 {
            print("Io burst failure: backend=% round=% elapsed_ms=% accepted_total=% handlers_finished_total=%\n", Io.backend_name(), it, now_ms() - started, diagnostics.accepted, diagnostics.handlers_finished, to_standard_error = true);
            print("Io burst client: connect=% first=% code=% write=% first=% code=% read=% first=% code=%\n", diagnostics.connect.count, diagnostics.connect.first_error, diagnostics.connect.first_platform_code, diagnostics.client_write.count, diagnostics.client_write.first_error, diagnostics.client_write.first_platform_code, diagnostics.client_read.count, diagnostics.client_read.first_error, diagnostics.client_read.first_platform_code, to_standard_error = true);
            print("Io burst server: accept=% first=% code=% read=% first=% code=% write=% first=% code=%\n", diagnostics.accept.count, diagnostics.accept.first_error, diagnostics.accept.first_platform_code, diagnostics.server_read.count, diagnostics.server_read.first_error, diagnostics.server_read.first_platform_code, diagnostics.server_write.count, diagnostics.server_write.first_error, diagnostics.server_write.first_platform_code, to_standard_error = true);
        }

        assert(failed == 0, "round %: % of % connections were not served", it, failed, COUNT);
    }

    // The handlers end when their client has closed, which can be after the round: they write to
    // `diagnostics`, so they must be done before it goes.
    while diagnostics.handlers_finished < diagnostics.accepted Io.sleep(1);

    assert(Io.close(listener) == .NONE);
    Io.wait(*acceptor_group);
}

test_accept_two_acceptors :: () {
    listener, error := Io.tcp_listen(LOOPBACK);

    assert(error == .NONE);

    address, _ := Io.local_address(listener);

    group: Io.Wait_Group;
    accepted: int;

    Io.add(*group, 2);
    Io.spawn(counting_acceptor, Acceptor_Job.{ listener, *group, *accepted });
    Io.spawn(counting_acceptor, Acceptor_Job.{ listener, *group, *accepted });
    Io.sleep(5);

    for 1..50 {
        client, connect_error := Io.connect(address);
        assert(connect_error == .NONE);

        Io.close(client);
    }

    while accepted < 50 Io.sleep(1);

    // Closing the listener ends both acceptors.
    Io.close(listener);
    Io.wait(*group);

    assert(accepted == 50, "accepted %", accepted);
}

test_close_with_queued_connections :: () {
    listener, error := Io.tcp_listen(LOOPBACK);

    assert(error == .NONE);

    address, _ := Io.local_address(listener);

    first, e1 := Io.connect(address);
    second, e2 := Io.connect(address);
    third, e3 := Io.connect(address);

    assert(e1 == .NONE && e2 == .NONE && e3 == .NONE);

    // The first accept may queue the other two ahead of time; closing the listener drops them.
    conn, accept_error := Io.accept(listener);

    assert(accept_error == .NONE);

    Io.sleep(5);
    assert(Io.close(listener) == .NONE);

    // The listener's port is free again, and a late accept on the closed listener fails.
    again, again_error := Io.tcp_listen(address);

    assert(again_error == .NONE, "relisten: %", again_error);
    Io.close(again);

    for Io.Tcp_Stream.[second, third] {
        buffer: [4] u8;
        count, read_error := Io.read(it, buffer);

        assert(count == 0 || read_error != .NONE, "a queued connection stayed open: % %", count, read_error);
    }

    Io.close(conn);
    Io.close(first);
    Io.close(second);
    Io.close(third);
}

test_close_now_releases_the_port :: () {
    close_now_releases(second_accept = false);
    close_now_releases(second_accept = true);
}

// With `second_accept`, another accept was started on the listener and given up on before the close; without,
// nothing is waiting on it.
close_now_releases :: (second_accept: bool) {
    // The port is kept busy by an accepted connection while the listener is gone, so no other
    // program can be handed it by the kernel in between. Listening on it again then relies on
    // address reuse (a port with a live connection, as after a server restart) and succeeds only
    // if `close(now = true)` released the listener itself.
    pair := make_pair();
    address, _ := Io.local_address(pair.listener);

    if second_accept {
        listener := pair.listener;
        error: Io.Io_Error;

        Io.with_deadline(5, #code {
            _, error = Io.accept(listener);
        });

        assert(error == .TIMED_OUT);
    }

    Io.close(pair.listener, now = true);
    Io.sleep(5);

    again, again_error := Io.tcp_listen(address);

    assert(again_error == .NONE, "relisten: %", again_error);

    Io.close(again);
    Io.close(pair.client);
    Io.close(pair.server);
}

// Threads: one scheduler each, listeners sharing a port

Shared_Port :: struct {
    port: u16;
    ready: s32;
    claimed: s32;
    done: s32;
    accepted: s32;
    failures: s32;
    listen_error: s32;
    diagnostic_count: s32;
}

shared: Shared_Port;

PORT_DIAGNOSTIC_LIMIT :: 32;

// Record only failed operations, with a bounded number of rows even if a peer keeps failing. Call it right
// after the failing operation: `platform_code` is the system's code for the fiber's last failure.
port_failure :: (stage: string, turn: int = -1, count: s64 = -1, error: Io.Io_Error = .NONE, first_byte: s64 = -1) {
    if Atomics.atomic_add(*shared.diagnostic_count, 1) >= PORT_DIAGNOSTIC_LIMIT return;
    print("IO_PORT_FAILURE stage=% port=% turn=% count=% error=% platform_code=% first_byte=%\n", stage, shared.port, turn, count, error, Io.last_platform_code(), first_byte, to_standard_error = true);
}

ping_connection :: (conn: Io.Tcp_Stream) {
    defer Io.close(conn);

    buffer: [4] u8;
    count, error := Io.read(conn, buffer);

    if error != .NONE || count != 1 {
        port_failure("server-read", count = count, error = error);
        return;
    }

    written, write_error := Io.write(conn, ([] u8).{ 1, buffer.data });
    if write_error != .NONE || written != 1 port_failure("server-write", count = written, error = write_error);
}

shared_accept_loop :: (listener: Io.Tcp_Listener) {
    while true {
        conn, error := Io.accept(listener);
        if error != .NONE {
            if Atomics.atomic_read(*shared.done) == 0 port_failure("server-accept", error = error);
            break;
        }

        Atomics.atomic_add(*shared.accepted, 1);
        Io.spawn(ping_connection, conn);
    }
}

thread_main :: () {
    me := Atomics.atomic_add(*shared.claimed, 1);

    // The first worker owns a port-zero listener before publishing its port through ready.
    if me != 0 {
        while Atomics.atomic_read(*shared.ready) == 0 Io.sleep(1);

        if Atomics.atomic_read(*shared.listen_error) != 0 {
            Atomics.atomic_add(*shared.ready, 1);
            return;
        }
    }

    port: u16;
    if me != 0 port = shared.port;

    listener, error := Io.tcp_listen(Io.address_v4(127, 0, 0, 1, port), reuse_port = true);
    if error == .NONE && me == 0 {
        address, address_error := Io.local_address(listener);
        if address_error == .NONE shared.port = address.port;
        else {
            Io.close(listener);
            error = address_error;
        }
    }

    if error != .NONE {
        // Publish setup failure so the peer can finish instead of waiting forever on ready.
        port_failure("listener-setup", turn = me, error = error);
        Atomics.atomic_write(*shared.listen_error, cast(s32) error);
        Atomics.atomic_write(*shared.done, 1);
        Atomics.atomic_add(*shared.ready, 1);

        return;
    }

    Io.spawn(shared_accept_loop, listener);

    Atomics.atomic_add(*shared.ready, 1);

    if me == 0 {
        while Atomics.atomic_read(*shared.ready) < 2 Io.sleep(1);

        for 1..20 {
            // The other thread's listen failed, so only this thread listens: skip the clients.
            if Atomics.atomic_read(*shared.listen_error) != 0 break;

            conn, connect_error := Io.connect(Io.address_v4(127, 0, 0, 1, shared.port));
            if connect_error != .NONE {
                port_failure("client-connect", turn = it, error = connect_error);
                Atomics.atomic_add(*shared.failures, 1);

                continue;
            }

            byte: u8 = 7;
            buffer: [4] u8;

            written, write_error := Io.write(conn, ([] u8).{ 1, *byte });

            count, read_error := Io.read(conn, buffer);

            if write_error != .NONE || written != 1 port_failure("client-write", turn = it, count = written, error = write_error);

            if read_error != .NONE || count != 1 || buffer[0] != 7 {
                port_failure("client-read", turn = it, count = count, error = read_error, first_byte = buffer[0]);
                Atomics.atomic_add(*shared.failures, 1);
            }

            Io.close(conn);
        }

        Atomics.atomic_write(*shared.done, 1);
    } else {
        while Atomics.atomic_read(*shared.done) == 0 Io.sleep(2);
    }

    Io.close(listener);
}

test_threads_share_a_port :: () {
    // io_run_threads starts its own schedulers and cannot run inside one, so this only asks for
    // the test; `run_group` calls `run_threads_here` after io_run has ended.
    pending_threads = true;
}

pending_threads: bool;

run_threads_here :: () {
    if !pending_threads return;

    // Hold the kernel-selected port continuously; unrelated test allocators cannot pick it
    // during a close-and-rebind gap. Both schedulers still own a listener and run the same clients.
    shared = .{};
    Io.io_run_threads(2, thread_main);

    if shared.listen_error != 0 || shared.failures != 0 || shared.accepted != 20 || shared.diagnostic_count != 0 {
        print("IO_PORT_FINAL port=% accepted=% failures=% ready=% claimed=% listen_error=% diagnostics=% (limit %)\n", shared.port, shared.accepted, shared.failures, shared.ready, shared.claimed, cast(Io.Io_Error) shared.listen_error, shared.diagnostic_count, PORT_DIAGNOSTIC_LIMIT, to_standard_error = true);
    }

    assert(shared.listen_error == 0, "listen with reuse_port: %", cast(Io.Io_Error) shared.listen_error);
    assert(shared.failures == 0, "% clients failed", shared.failures);
    assert(shared.accepted == 20, "accepted % connections", shared.accepted);
}

// Files

// The folder the file tests write in, made by `make_scratch` in the system's temporary folder. Each
// process has its own: the runner starts a test's interpreted and native runs at once.
scratch: string;
scratch_dir: Files.Temp_Dir;

make_scratch :: () {
    if scratch return;

    failure: Files.Fs_Failure;

    scratch_dir, failure = Files.make_temp_dir("io-engine-");

    assert(!Files.failed(failure), "making the scratch folder: %", failure);

    scratch = scratch_dir.path;
}

// Deletes the scratch folder and what the tests left in it. `make_scratch` makes a new one on the next call.
remove_scratch :: () {
    if !scratch.count return;

    failure := Files.remove_temp_dir(*scratch_dir);

    assert(!Files.failed(failure), "removing the scratch folder: %", failure);

    scratch = "";
}

test_file_round_trip :: () {
    make_scratch();

    path := tprint("%/round-trip.bin", scratch);

    small := "hello, files";

    written := Io.write_file(path, small);

    assert(written == .NONE, "writing the small file: %", written);

    content, error := Io.read_file(path);

    assert(error == .NONE && string.{ content.count, content.data } == small, "small file: % %", error, content.count);
    free(content.data);

    // Larger than any read buffer the engine might use.
    SIZE :: 300_001;

    data := NewArray(SIZE, u8, false);

    defer free(data.data);

    for 0..SIZE - 1 data[it] = pattern(9, 1, it);

    assert(Io.write_file(path, data) == .NONE);

    content, error = Io.read_file(path);
    assert(error == .NONE && content.count == SIZE, "large file: % %", error, content.count);

    same := true;

    for 0..SIZE - 1 {
        if content[it] != data[it] {
            same = false;

            break;
        }
    }

    assert(same, "large file content differs");
    free(content.data);

    // An empty file.
    assert(Io.write_file(path, "") == .NONE);

    content, error = Io.read_file(path);
    assert(error == .NONE && content.count == 0);
    free(content.data);
}

test_file_modes_and_offsets :: () {
    make_scratch();

    path := tprint("%/modes.txt", scratch);

    file, error := Io.open_file(path, .WRITE);

    assert(error == .NONE, "open for writing: %", error);

    count, write_error := Io.write(*file, "0123456789");

    assert(write_error == .NONE && count == 10);
    assert(file.position == 10);

    // Positional writes leave the position alone and may extend the file.
    count, write_error = Io.write_at(*file, "ab", 3);
    assert(write_error == .NONE && count == 2 && file.position == 10);

    count, write_error = Io.write_at(*file, "Z", 12);
    assert(write_error == .NONE && count == 1);

    size, size_error := Io.file_size(*file);

    assert(size_error == .NONE && size == 13, "size %", size);

    assert(Io.close(*file) == .NONE);

    file, error = Io.open_file(path, .READ);
    assert(error == .NONE);

    buffer: [32] u8;

    count, error = Io.read(*file, .{ 4, buffer.data });
    assert(error == .NONE && count == 4 && string.{ 4, buffer.data } == "012a", "read: '%'", string.{ 4, buffer.data });
    assert(file.position == 4);

    count, error = Io.read(*file, buffer);
    assert(error == .NONE && count == 9, "read the rest: %", count);
    assert(buffer[0] == #char "b" && buffer[8] == #char "Z");

    // At the end: 0 bytes, no error, and again.
    for 1..2 {
        count, error = Io.read(*file, buffer);
        assert(error == .NONE && count == 0);
    }

    count, error = Io.read_at(*file, .{ 3, buffer.data }, 7);
    assert(error == .NONE && count == 3 && string.{ 3, buffer.data } == "789");

    count, error = Io.read_at(*file, buffer, 1000);
    assert(error == .NONE && count == 0);

    // A file opened for reading cannot be written.
    _, write_error = Io.write_at(*file, "x", 0);
    assert(write_error != .NONE, "writing to a read-only file succeeded");
    assert(Io.last_platform_code() != 0);

    assert(Io.close(*file) == .NONE);

    // Append adds to the end of what is there.
    file, error = Io.open_file(path, .APPEND);
    assert(error == .NONE);
    Io.write(*file, "+");
    assert(file.position == 14, "the position after appending is %", file.position);
    Io.write(*file, "+");
    assert(file.position == 15, "the position after appending is %", file.position);
    Io.close(*file);

    content, read_error := Io.read_file(path);

    assert(read_error == .NONE && content.count == 15, "appended file: % with % bytes", read_error, content.count);
    assert(string.{ 2, content.data + 13 } == "++", "appended: '%'", string.{ content.count, content.data });
    free(content.data);

    // Read-write keeps the content.
    file, error = Io.open_file(path, .READ_WRITE);
    assert(error == .NONE);

    Io.write_at(*file, "XY", 0);
    count, error = Io.read_at(*file, .{ 4, buffer.data }, 0);
    assert(error == .NONE && string.{ 4, buffer.data } == "XY2a");

    Io.close(*file);
}

test_file_errors :: () {
    make_scratch();

    _, error := Io.open_file(tprint("%/does-not-exist", scratch), .READ);

    assert(error == .NOT_FOUND, "missing file gave %", error);
    assert(Io.last_platform_code() != 0);

    _, error = Io.read_file(tprint("%/also-missing", scratch));
    assert(error == .NOT_FOUND);

    _, error = Io.open_file(scratch, .WRITE);
    assert(error == .IS_A_DIRECTORY, "opening a directory for writing gave %", error);

    // Some files have no size to ask for, and are still read to their end.
    #if OS == .LINUX {
        status, status_error := Io.read_file("/proc/self/status");

        assert(status_error == .NONE && status.count > 0, "reading a /proc file gave %", status_error);
        free(status.data);

        _, shared_error := Io.read_file("/dev/shm");

        assert(shared_error == .IS_A_DIRECTORY, "reading a directory gave %", shared_error);
    }

    _, error = Io.open_file(tprint("%/no-such-directory/file", scratch), .WRITE);
    assert(error == .NOT_FOUND, "missing directory gave %", error);

    // The system would take a path only up to its zero byte, and open something else.
    cut := tprint("%/cut\0.txt", scratch);

    _, error = Io.open_file(cut, .WRITE);
    assert(error == .INVALID, "a path with a zero byte gave %", error);
    _, cut_failure := Files.stat(tprint("%/cut", scratch));

    assert(Files.failed(cut_failure), "the path was cut at its zero byte");

    #if OS != .WINDOWS {
        _, error = Io.open_stream_file("/dev/null\0x");
        assert(error == .INVALID, "a stream path with a zero byte gave %", error);
    }
}

File_Job :: struct {
    index: int;
    group: *Io.Wait_Group;
    failures: *int;
}

file_fiber :: (job: File_Job) {
    defer Io.done(job.group);

    path := tprint("%/parallel-%.bin", scratch, job.index);

    data := NewArray(20_000 + job.index * 100, u8, false);

    defer free(data.data);

    for *data it.* = pattern(job.index, 0, it_index);

    if Io.write_file(path, data) != .NONE {
        job.failures.* += 1;

        return;
    }

    Io.yield();

    content, error := Io.read_file(path);

    defer free(content.data);

    if error != .NONE || content.count != data.count {
        job.failures.* += 1;

        return;
    }

    for 0..data.count - 1 {
        if content[it] != data[it] {
            job.failures.* += 1;

            return;
        }
    }
}

test_files_from_many_fibers :: () {
    make_scratch();

    group: Io.Wait_Group;
    failures := 0;

    Io.add(*group, 12);
    for 1..12 Io.spawn(file_fiber, File_Job.{ it, *group, *failures });

    Io.wait(*group);
    assert(failures == 0, "% file fibers failed", failures);
}

Big_Read :: struct {
    file: Io.Io_File;
    result: *Io.Io_Error;
    count: *int;
    group: *Io.Wait_Group;
}

big_reader :: (job: Big_Read) {
    defer Io.done(job.group);

    BYTES :: 1_500_000;

    buffer := NewArray(BYTES, u8, false);

    defer free(buffer.data);

    job.count.*, job.result.* = Io.read_at(*job.file, buffer, 0);
}

// A large read can be out (on the thread pool, in an IoRing, in the kernel) when another fiber
// cancels the reader or closes the file. Neither may crash or lose the buffer: the reader ends
// with its data, or with the cancel or close error, and the scheduler stays usable.
test_file_cancel_and_close_under_read :: () {
    make_scratch();

    path := tprint("%/big-read.bin", scratch);
    data := NewArray(1_500_000, u8, false);

    defer free(data.data);

    memset(data.data, 7, data.count);

    assert(Io.write_file(path, data) == .NONE);

    for variant: 0..1 {
        file, error := Io.open_file(path, .READ);

        assert(error == .NONE, "open: %", error);

        group: Io.Wait_Group;
        result: Io.Io_Error;
        count := -1;

        Io.add(*group);
        handle := Io.spawn(big_reader, Big_Read.{ file, *result, *count, *group });

        // The reader runs until it waits for its read.
        Io.yield();

        if variant == 0 {
            Io.cancel(handle);
            Io.wait(*group);

            assert(result == .NONE || result == .CANCELED, "read canceled under way gave %", result);
            assert(Io.close(*file) == .NONE);
        } else {
            assert(Io.close(*file) == .NONE);
            Io.wait(*group);

            assert(result == .NONE || result == .CLOSED || result == .INVALID || result == .OTHER, "read closed under way gave %", result);
        }

        if result == .NONE assert(count == data.count, "read % of %", count, data.count);
    }

    // The scheduler and the files still work.
    content, read_error := Io.read_file(path);

    assert(read_error == .NONE && content.count == data.count);
    free(content.data);
}

// wait_readable

Wait_Job :: struct {
    stream: Io.Tcp_Stream;
    result: *Io.Io_Error;
    after: *Io.Io_Error;
    group: *Io.Wait_Group;
}

wait_until_canceled :: (job: Wait_Job) {
    defer Io.done(job.group);

    job.result.* = Io.wait_readable(job.stream);

    // Cancellation is sticky, like for every other wait.
    job.after.* = Io.wait_readable(job.stream);
}

Late_Write :: struct {
    stream: Io.Tcp_Stream;
    delay: s64;
    group: *Io.Wait_Group;
}

write_later :: (job: Late_Write) {
    defer Io.done(job.group);

    Io.sleep(job.delay);
    Io.write(job.stream, "x");
}

// Edge-triggered readiness (epoll): data and the end of the stream that arrived before anyone
// looked are still found, and a wait on a drained socket does not report it readable because of an
// arrival that was read already.
test_readiness_after_early_reads :: () {
    pair := make_pair();
    buffer: [64] u8;

    // Data and then the end of the stream, both there before the first read.
    Io.write(pair.client, "abc");
    Io.shutdown_write(pair.client);
    Io.sleep(5);

    count, error := Io.read(pair.server, buffer);

    assert(error == .NONE && count == 3, "first read gave % %", count, error);

    Io.with_deadline(1000, #code {
        count, error = Io.read(pair.server, buffer);
    });

    assert(error == .NONE && count == 0, "the end of the stream was not seen: % %", count, error);
    assert(Io.wait_readable(pair.server) == .NONE);

    close_pair(pair);

    // A second arrival whose event is still on its way when the data is read.
    pair = make_pair();

    // Waiting once registers the socket with epoll.
    Io.with_deadline(5, #code {
        error = Io.wait_readable(pair.server);
    });

    assert(error == .TIMED_OUT);

    _, write_error := Io.write(pair.client, "a");

    assert(write_error == .NONE);

    Io.with_deadline(1000, #code {
        error = Io.wait_readable(pair.server);
    });

    assert(error == .NONE, "wait_readable: %", error);

    _, write_error = Io.write(pair.client, "b");
    assert(write_error == .NONE);

    count, error = Io.read(pair.server, buffer);

    assert(error == .NONE && count >= 1, "read gave % %", count, error);

    // "b" may have been read with "a" or may still be there.
    if count == 1 {
        count, error = Io.read(pair.server, buffer);

        assert(error == .NONE && count == 1);
    }

    Io.with_deadline(30, #code {
        error = Io.wait_readable(pair.server);
    });

    assert(error == .TIMED_OUT, "wait_readable on a drained socket gave %", error);

    // And it still works when something does arrive.
    _, write_error = Io.write(pair.client, "c");
    assert(write_error == .NONE);

    Io.with_deadline(1000, #code {
        error = Io.wait_readable(pair.server);
    });

    assert(error == .NONE, "wait_readable after more data: %", error);

    count, error = Io.read(pair.server, buffer);

    assert(error == .NONE && count == 1 && buffer[0] == #char "c");

    close_pair(pair);
}

// A fiber that waits idle gives back the stack it used below its current frame; what it keeps in
// its live frames must survive, and the dead part must work again afterwards.
Stack_Job :: struct {
    stream: Io.Tcp_Stream;
    ok: *bool;
    group: *Io.Wait_Group;
}

touch_stack :: (depth: int, seed: u8) -> int {
    block: [1024] u8;

    for *block it.* = cast(u8) ((it_index + depth) & 255) ^ seed;

    sum := 0;

    if depth > 0 sum = touch_stack(depth - 1, seed);

    for block sum += it;

    return sum;
}

stack_sleeper :: (job: Stack_Job) {
    defer Io.done(job.group);

    live: [2000] u8;

    for *live it.* = cast(u8) ((it_index * 7) & 255);

    before := touch_stack(40, 1);

    error := Io.wait_readable(job.stream);

    intact := error == .NONE;

    for live {
        if it != cast(u8) ((it_index * 7) & 255) intact = false;
    }

    if touch_stack(40, 1) != before intact = false;

    job.ok.* = intact;
}

test_wait_readable_keeps_the_stack :: () {
    pair := make_pair();

    group: Io.Wait_Group;
    ok := false;

    Io.add(*group);
    Io.spawn(stack_sleeper, Stack_Job.{ pair.server, *ok, *group });
    Io.sleep(10);

    Io.write(pair.client, "x");
    Io.wait(*group);

    assert(ok, "the stack changed across an idle wait");

    close_pair(pair);
}

// `wait_readable` returns when a read would not wait, without taking anything: not before, not
// again after, and the same through a Reader.
test_wait_readable :: () {
    pair := make_pair();
    buffer: [16] u8;
    error: Io.Io_Error;

    // Nothing there: the deadline ends it, and the connection is fine.
    started := now_ms();

    Io.with_deadline(60, #code {
        error = Io.wait_readable(pair.client);
    });

    elapsed := now_ms() - started;

    assert(error == .TIMED_OUT, "wait with nothing to read gave %", error);
    assert(elapsed >= 55 && elapsed < 1500, "timed out after % ms", elapsed);
    assert(!Io.is_canceled());

    // Data arriving while it waits.
    group: Io.Wait_Group;

    Io.add(*group);
    Io.spawn(write_later, Late_Write.{ pair.server, 20, *group });

    error = Io.wait_readable(pair.client);

    assert(error == .NONE, "wait for data gave %", error);
    Io.wait(*group);

    // It took nothing: still readable, and the read gets the byte.
    assert(Io.wait_readable(pair.client) == .NONE, "a second wait for the same byte");

    count, read_error := Io.read(pair.client, buffer);

    assert(read_error == .NONE && count == 1 && buffer[0] == #char "x", "read after a wait gave % %", count, read_error);

    // Through a Reader, with data already there.
    source := Io.reader_of(pair.client);

    assert(Io.can_wait_readable(source));

    Io.write(pair.server, "yz");

    assert(Io.wait_readable(source) == .NONE, "wait through a reader");

    count, read_error = Io.read(source, buffer);
    assert(read_error == .NONE && count >= 1, "read through a reader: % %", count, read_error);

    // The end of the stream is readable.
    Io.close(pair.server);

    assert(Io.wait_readable(pair.client) == .NONE, "wait for the end of the stream");

    // "yz" may still be in flight as one more read; then the end.
    while read_error == .NONE && count > 0 {
        count, read_error = Io.read(pair.client, buffer);
    }

    assert(read_error == .NONE && count == 0, "end of stream gave % %", count, read_error);

    // An expired deadline fails the call before it starts.
    Io.with_deadline(0, #code {
        error = Io.wait_readable(pair.client);
    });

    assert(error == .TIMED_OUT, "wait under an expired deadline gave %", error);

    Io.close(pair.client);
    Io.close(pair.listener);
}

// A reader that cannot wait says so.
test_wait_readable_unsupported :: () {
    near, far := Io.make_pipe();

    reader := Io.reader_of(near);

    assert(!Io.can_wait_readable(reader));
    assert(Io.wait_readable(reader) == .UNSUPPORTED, "a pipe reader cannot wait");

    own := Io.Reader.{ null, null, null, null };

    assert(!Io.can_wait_readable(own) && Io.wait_readable(own) == .UNSUPPORTED);

    Io.close(near);
    Io.close(far);
}

test_cancel_wait_readable :: () {
    pair := make_pair();

    group: Io.Wait_Group;
    result, after: Io.Io_Error;

    Io.add(*group);
    handle := Io.spawn(wait_until_canceled, Wait_Job.{ pair.client, *result, *after, *group });

    Io.sleep(10);
    assert(result == .NONE, "still waiting");

    started := now_ms();

    Io.cancel(handle);
    Io.wait(*group);

    assert(result == .CANCELED, "wait after cancel gave %", result);
    assert(after == .CANCELED, "a second wait in a canceled fiber gave %", after);
    assert(now_ms() - started < 1000, "cancel took % ms", now_ms() - started);

    // The socket is untouched: data still arrives.
    Io.write(pair.server, "ok");
    assert(Io.wait_readable(pair.client) == .NONE);

    close_pair(pair);
}

wait_once :: (job: Wait_Job) {
    defer Io.done(job.group);

    job.result.* = Io.wait_readable(job.stream);
}

test_close_wakes_wait_readable :: () {
    pair := make_pair();

    group: Io.Wait_Group;
    result, after: Io.Io_Error;

    Io.add(*group);
    Io.spawn(wait_once, Wait_Job.{ pair.client, *result, *after, *group });
    Io.sleep(10);

    assert(Io.close(pair.client) == .NONE);
    assert(Io.wait(*group) == .NONE);
    assert(result == .CLOSED, "closed under a wait gave %", result);

    Io.close(pair.server);
    Io.close(pair.listener);
}

Race_Job :: struct {
    stream: Io.Tcp_Stream;
    delay: s64;
    group: *Io.Wait_Group;
}

race_writer :: (job: Race_Job) {
    defer Io.done(job.group);

    Io.sleep(job.delay);
    Io.write(job.stream, "r");
}

// The deadline, the data and the wake-up land together: the waiter wakes once, with either answer,
// and the byte is always there for the read that follows.
test_wait_readable_races_deadline :: () {
    pair := make_pair();
    buffer: [4] u8;

    for 1..60 {
        group: Io.Wait_Group;

        Io.add(*group);
        Io.spawn(race_writer, Race_Job.{ pair.server, it % 3, *group });

        error: Io.Io_Error;

        Io.with_deadline(1 + it % 2, #code {
            error = Io.wait_readable(pair.client);
        });

        assert(error == .NONE || error == .TIMED_OUT, "race gave %", error);

        // Either way the byte arrives and is read exactly once.
        count, read_error := Io.read(pair.client, buffer);

        assert(read_error == .NONE && count == 1, "read after a race gave % %", count, read_error);

        Io.wait(*group);
    }

    close_pair(pair);
}

run_wait_readable :: () {
    last_backend = Io.backend_name();

    test_wait_readable();
    test_wait_readable_unsupported();
    test_cancel_wait_readable();
    test_close_wakes_wait_readable();
    test_wait_readable_races_deadline();
    test_wait_readable_keeps_the_stack();
    test_readiness_after_early_reads();
}

// Groups

last_backend: string;

// Unix-domain sockets

#if OS != .WINDOWS {
    test_libc :: #system_library "libc";
    unlink_test_socket :: (path: *u8) -> s32 #foreign test_libc "unlink";
    getpid_test :: () -> s32 #foreign test_libc "getpid";
}

test_unix_sockets :: () {
    #if OS == .WINDOWS {
        client, error := Io.connect_unix("x");
        assert(error == .UNSUPPORTED);
    } else {
        path := tprint("/tmp/jai-io-%-%.sock", getpid_test(), Io.backend_name());

        listener, error := Io.unix_listen(path, replace = true);

        assert(error == .NONE, "unix_listen: %", error);

        client: Io.Tcp_Stream;
        client, error = Io.connect_unix(path);
        assert(error == .NONE, "connect_unix: %", error);

        server: Io.Tcp_Stream;
        server, error = Io.accept(listener);
        assert(error == .NONE, "accept: %", error);

        Io.write(client, "ping");
        buffer: [16] u8;
        count, read_error := Io.read(server, buffer);

        assert(read_error == .NONE && count == 4 && buffer[0] == #char "p", "server read % %", count, read_error);

        Io.write(server, "pong!");
        count, read_error = Io.read(client, buffer);
        assert(read_error == .NONE && count == 5 && buffer[4] == #char "!", "client read % %", count, read_error);

        // A deadline on a quiet connection.
        started := now_ms();

        Io.with_deadline(60, #code {
            count, read_error = Io.read(client, buffer);
        });
        assert(read_error == .TIMED_OUT && count == 0, "deadline read % %", count, read_error);
        assert(now_ms() - started < 1500);

        // Closing one end is the end of stream for the other.
        Io.close(server);
        count, read_error = Io.read(client, buffer);
        assert(read_error == .NONE && count == 0, "end of stream % %", count, read_error);

        Io.close(client);
        Io.close(listener);

        // No listener any more: the file is still there but refuses.
        _, refused_error := Io.connect_unix(path);

        assert(refused_error == .CONNECTION_REFUSED, "stale socket: %", refused_error);

        // A listener whose backlog is full refuses at once, on every engine.
        unlink_test_socket(temp_c_string(path));

        // Not 0, which BSD and macOS take as the system's largest backlog. Linux queues one more than asked.
        small, small_error := Io.unix_listen(path, backlog = 1);

        assert(small_error == .NONE, "unix_listen: %", small_error);

        waiting: [3] Io.Tcp_Stream;
        full_error: Io.Io_Error;

        Io.with_deadline(5000, #code {
            for *waiting {
                it.*, full_error = Io.connect_unix(path);
                if full_error != .NONE break;
            }
        });

        assert(full_error == .CONNECTION_REFUSED, "a full backlog: %", full_error);
        for waiting Io.close(it);

        Io.close(small);

        // Without `replace` an existing file blocks the bind.
        _, stale_error := Io.unix_listen(path);

        assert(stale_error == .ADDRESS_IN_USE, "listen over a file: %", stale_error);

        unlink_test_socket(temp_c_string(path));

        _, missing_error := Io.connect_unix(path);

        assert(missing_error == .NOT_FOUND, "missing socket: %", missing_error);

        // Paths that cannot be a socket address fail instead of being cut short.
        long: [200] u8;
        for *long it.* = #char "a";

        _, long_error := Io.connect_unix(string.{ 200, long.data });

        assert(long_error == .INVALID, "long path: %", long_error);
        // A path the size of `sun_path` leaves no room for its terminator.
        #if OS == .MACOS sun_path_size :: 104;
        else sun_path_size :: 108;

        _, long_error = Io.connect_unix(string.{ sun_path_size, long.data });
        assert(long_error == .INVALID, "%-byte path: %", sun_path_size, long_error);
        _, empty_error := Io.unix_listen("");

        assert(empty_error == .INVALID, "empty path: %", empty_error);
    }
}

run_tcp :: () {
    last_backend = Io.backend_name();

    test_addresses();
    test_echo_many_clients();
    test_large_transfer();
    test_end_of_stream();
    test_connection_reset();
    test_connection_refused();
    test_closed_handles();
    test_address_in_use();
    test_local_and_peer_address();
    test_close_wakes_waiters();
    test_accept_backlog();
    test_accept_across_runs();
    test_accept_left_by_another_thread();
    test_streams_across_runs();
    test_accept_bursts();
    test_accept_two_acceptors();
    test_close_with_queued_connections();
    test_close_now_releases_the_port();
    test_unix_sockets();
    test_resolve();
    test_resolve_coalesces();
    test_resolver_helpers_bounded();
    run_wait_readable();
}

run_timeouts :: () {
    last_backend = Io.backend_name();

    test_sleep_uses_the_engine();
    test_read_deadline();
    test_deadline_nesting();
    test_deadline_sleep_and_accept();
    test_cancel_accept();
    test_cancel_read();
    test_cancel_write();
    test_run_ends_blocked_fibers();
}

run_files :: () {
    last_backend = Io.backend_name();

    // First: the other tests may start kernel threads of their own.
    #if OS == .LINUX test_named_pipe_without_kernel_threads();

    test_file_round_trip();
    test_file_modes_and_offsets();
    test_file_errors();
    test_files_from_many_fibers();
    test_file_cancel_and_close_under_read();

    #if OS != .WINDOWS {
        test_named_pipe_as_a_file();
        test_named_pipe_alone();
    }
}

#if OS != .WINDOWS {
    suite_mkfifo :: (path: *u8, mode: u32) -> s32 #foreign suite_libc "mkfifo";
    suite_open :: (path: *u8, flags: s32) -> s32 #foreign suite_libc "open";
    suite_close :: (fd: s32) -> s32 #foreign suite_libc "close"; @FreesArgument
    suite_unlink :: (path: *u8) -> s32 #foreign suite_libc "unlink";

    // A named pipe is read and written like a file, and only the fiber that uses it waits.
    test_named_pipe_as_a_file :: () {
        make_scratch();

        path := tprint("%/named-pipe", scratch);

        assert(suite_mkfifo(temp_c_string(path), 0x180) == 0);

        // Open both ways, so that no other open waits for the other end.
        held := suite_open(temp_c_string(path), 2);

        assert(held >= 0);

        Fed :: struct {
            path: string;
            held: s32;
            ticks: int;
            done: bool;
        }

        fed := Fed.{ path = path, held = held };

        Io.spawn((fed: *Fed) {
            while !fed.done {
                Io.sleep(1);
                fed.ticks += 1;
            }
        }, *fed);

        Io.spawn((fed: *Fed) {
            Io.sleep(20);
            assert(Io.write_file(fed.path, "through a pipe") == .NONE);
            Io.sleep(20);
            suite_close(fed.held); // the last writer: the reader meets the end
        }, *fed);

        data, error := Io.read_file(path);

        fed.done = true;

        assert(error == .NONE && cast(string) data == "through a pipe", "read a pipe: % '%'", error, cast(string) data);
        assert(fed.ticks > 5, "the other fibers stood still");
        free(data.data);
        Io.sleep(5); // the ticking fiber leaves before its state does
        suite_unlink(temp_c_string(path));
    }

    // A kernel thread that finishes a read can keep the pipe open after `close`, and the next writer then writes to nobody.
    #if OS == .LINUX test_named_pipe_without_kernel_threads :: () {
        make_scratch();

        path := tprint("%/quiet-pipe", scratch);

        assert(suite_mkfifo(temp_c_string(path), 0x180) == 0);

        before := thread_ids();

        defer Files.free_entries(before);

        for 1..3 {
            Io.spawn((path: *string) {
                Io.sleep(10);
                assert(Io.write_file(path.*, "quiet") == .NONE);
            }, *path);

            data, error := Io.read_file(path);

            assert(error == .NONE && cast(string) data == "quiet", "read a pipe: % '%'", error, cast(string) data);
            free(data.data);
        }

        after := thread_ids();

        defer Files.free_entries(after);

        // A thread of an earlier test may end in the meantime.
        for thread: after {
            known := false;

            for before if it.name == thread.name known = true;

            assert(known, "reading a named pipe started the kernel thread %", thread.name);
        }

        suite_unlink(temp_c_string(path));
    }

    // The ids of this process's threads, those the kernel runs for io_uring included. One that ends
    // while they are listed may be missing.
    #if OS == .LINUX thread_ids :: () -> [] Files.Entry {
        entries, _, _ := Files.list("/proc/self/task", .{ include_directories = true });

        assert(entries.count > 0);

        return entries;
    }

    // Whichever end of a named pipe is opened first waits for the other, and keeps no other fiber waiting.
    test_named_pipe_alone :: () {
        path := tprint("%/lone-pipe", scratch);

        assert(suite_mkfifo(temp_c_string(path), 0x180) == 0);

        Io.spawn((path: *string) {
            Io.sleep(20);
            assert(Io.write_file(path.*, "after the reader") == .NONE);
        }, *path);

        data, error := Io.read_file(path);

        assert(error == .NONE && cast(string) data == "after the reader", "the reader first: % '%'", error, cast(string) data);
        free(data.data);

        Io.spawn((path: *string) {
            assert(Io.write_file(path.*, "before the reader") == .NONE);
        }, *path);

        Io.sleep(20);
        data, error = Io.read_file(path);

        assert(error == .NONE && cast(string) data == "before the reader", "the writer first: % '%'", error, cast(string) data);
        free(data.data);

        // With no other end the wait keeps to its limit.
        buffer: [4] u8;
        file, opened := Io.open_stream_file(path);

        assert(opened == .NONE);

        Io.with_deadline(20, #code {
            _, late := Io.read(*file, buffer);
            assert(late == .TIMED_OUT, "a read with no writer: %", late);
        });

        Io.close(*file);

        Io.with_deadline(20, #code {
            late := Io.write_file(path, "nobody");
            assert(late == .TIMED_OUT, "a write with no reader: %", late);
        });

        suite_unlink(temp_c_string(path));
    }
}

run_all :: () {
    last_backend = Io.backend_name();

    run_tcp();
    run_udp();
    run_timeouts();
    run_files();
    test_threads_share_a_port();
}

#if OS == .WINDOWS {
    Windows :: #import "Windows";

    set_env :: (name: string, value: string) {
        Windows.SetEnvironmentVariableA(temp_c_string(name), temp_c_string(value));
    }
} else {
    suite_setenv :: (name: *u8, value: *u8, overwrite: s32) -> s32 #foreign suite_libc "setenv";
    suite_libc :: #system_library "libc";

    set_env :: (name: string, value: string) {
        suite_setenv(temp_c_string(name), temp_c_string(value), 1);
    }
}

slow_lookup_checks :: () {
    test_cancel_resolve();
    test_cancel_shared_lookup();
}

// Runs `group` on a new scheduler and the checks that need the scheduler to be over. The lookup
// cancel checks run on schedulers of their own whose lookups are slowed down
// (`JAI_IO_RESOLVE_DELAY_MS`), so the cancel always finds a lookup that is still under way; a real
// lookup of "localhost" can answer before the fiber that asked has even parked.
run_group :: (group: () -> ()) {
    Io.io_run(group);

    set_env("JAI_IO_RESOLVE_DELAY_MS", "200");
    Io.io_run(slow_lookup_checks);
    Io.io_run(test_run_ends_with_lookup_under_way);
    set_env("JAI_IO_RESOLVE_DELAY_MS", "");

    if acceptor_started {
        assert(acceptor_finished, "the blocked accept never returned");
        acceptor_started = false;
    }

    if pending_threads {
        run_threads_here();
        pending_threads = false;
    }

    remove_scratch();
}
