// A closed socket or file stays closed when the system gives its number to the next one: a
// read, write, `accept` or `close` through the old value must not reach the new one.
#import "File";
#import "Thread";

CLOSED_PATH :: "jacket-io-closed-handles.txt";

// Windows picks handle values itself; elsewhere the lowest free number is taken at once.
same_number :: (old: s64, new: s64) {
    #if OS != .WINDOWS assert(old == new, "the number was not reused (% then %), so nothing is tested", old, new);
}

write_status :: (stream: Io.Tcp_Stream, text: string) -> Io.Io_Error {
    _, error := Io.write(stream, text);
    return error;
}

write_status :: (writer: Io.Writer, text: string) -> Io.Io_Error {
    _, error := Io.write(writer, text);
    return error;
}

closed_listeners :: () {
    old, error := Io.tcp_listen("127.0.0.1:0");

    assert(error == .NONE);
    Io.close(old);

    listener, listen_error := Io.tcp_listen("127.0.0.1:0");

    assert(listen_error == .NONE);
    defer Io.close(listener);
    same_number(old.handle.fd, listener.handle.fd);

    address, _ := Io.local_address(listener);
    client, connect_error := Io.connect(address);

    assert(connect_error == .NONE);
    defer Io.close(client);

    // The waiting connection belongs to the new listener.
    _, stale_error := Io.accept(old);

    assert(stale_error == .CLOSED, "accept on a closed listener gave %", stale_error);
    assert(Io.close(old) == .CLOSED);

    server, accept_error := Io.accept(listener);

    assert(accept_error == .NONE, "the new listener lost its connection: %", accept_error);
    Io.close(server);
}

closed_streams :: () {
    listener, _ := Io.tcp_listen("127.0.0.1:0");

    defer Io.close(listener);
    address, _ := Io.local_address(listener);

    // The accepted end is made and closed first, so the next client takes its number.
    first, _ := Io.connect(address);
    old, _ := Io.accept(listener);
    old_reader := Io.reader_of(old);
    old_writer := Io.writer_of(old);

    Io.close(old);

    client, connect_error := Io.connect(address);

    assert(connect_error == .NONE);
    defer Io.close(client);
    same_number(old.handle.fd, client.handle.fd);

    server, _ := Io.accept(listener);

    defer Io.close(server);
    defer Io.close(first);

    assert(write_status(server, "for the new one") == .NONE);

    buffer: [32] u8;
    count, read_error := Io.read(old, buffer);

    assert(read_error == .CLOSED && !count, "read gave % bytes and %", count, read_error);
    _, read_error = Io.read(old_reader, buffer);
    assert(read_error == .CLOSED, "the old reader gave %", read_error);
    assert(Io.wait_readable(old) == .CLOSED);
    assert(write_status(old, "stray") == .CLOSED);
    assert(write_status(old_writer, "stray") == .CLOSED);
    assert(Io.shutdown_write(old) == .CLOSED);
    _, address_error := Io.peer_address(old);

    assert(address_error == .CLOSED);
    assert(Io.close(old) == .CLOSED);
    assert(Io.close(old_reader) == .CLOSED);
    Io.close(old, now = true);

    // The new socket was left alone: its bytes are there, and it still writes.
    count, read_error = Io.read(client, buffer);
    assert(read_error == .NONE && cast(string) array_view(buffer, 0, count) == "for the new one", "% %", count, read_error);
    assert(write_status(client, "back") == .NONE);
    count, read_error = Io.read(server, buffer);
    assert(read_error == .NONE && cast(string) array_view(buffer, 0, count) == "back", "stray bytes: % %", count, read_error);
}

closed_files :: () {
    old, error := Io.open_file(CLOSED_PATH, .WRITE);

    assert(error == .NONE);
    stale := old;

    Io.close(*old);

    file, open_error := Io.open_file(CLOSED_PATH, .WRITE);

    assert(open_error == .NONE);
    same_number(stale.handle.fd, file.handle.fd);

    _, write_error := Io.write(*stale, cast([] u8) "stray");

    assert(write_error == .CLOSED, "%", write_error);
    _, size_error := Io.file_size(*stale);

    assert(size_error == .CLOSED);
    assert(Io.close(*stale) == .CLOSED);

    size, _ := Io.file_size(*file);

    assert(size == 0 && Io.close(*file) == .NONE);
}

// A wait that is already pending ends with `.CLOSED` too, and does not move on to the socket
// that takes the number.
Pending :: struct {
    listener: Io.Tcp_Listener;
    stream: Io.Tcp_Stream;
    read_error: Io.Io_Error;
    accept_error: Io.Io_Error;
    done: Io.Wait_Group;
}

closed_while_waiting :: () {
    pair := make_pair();
    other, _ := Io.tcp_listen(LOOPBACK);

    pending := Pending.{ listener = other, stream = pair.server };

    Io.add(*pending.done, 2);

    Io.spawn((pending: *Pending) {
        buffer: [8] u8;
        _, pending.read_error = Io.read(pending.stream, buffer);

        Io.done(*pending.done);
    }, *pending);

    Io.spawn((pending: *Pending) {
        _, pending.accept_error = Io.accept(pending.listener);

        Io.done(*pending.done);
    }, *pending);

    Io.sleep(20);
    assert(Io.close(pair.server) == .NONE);
    assert(Io.close(other) == .NONE);

    again := make_pair();

    Io.write(again.client, "not for the old reader");
    Io.wait(*pending.done);
    assert(pending.read_error == .CLOSED, "a pending read ended with %", pending.read_error);
    assert(pending.accept_error == .CLOSED, "a pending accept ended with %", pending.accept_error);

    buffer: [64] u8;
    count, error := Io.read(again.server, buffer);

    assert(error == .NONE && count == 22, "% %", count, error);
    Io.close(again.client);
    Io.close(again.server);
    Io.close(again.listener);
    Io.close(pair.client);
    Io.close(pair.listener);
}

// A write still queued when its file is closed ends `.CLOSED` or writes to that file, never to
// the file that takes the number next.
QUEUED_FILES :: 24;

Queued :: struct {
    files: [QUEUED_FILES] Io.Io_File;
    errors: [QUEUED_FILES] Io.Io_Error;
    data: [] u8;
    done: Io.Wait_Group;
}

Queued_One :: struct {
    queued: *Queued;
    index: s64;
}

closed_with_writes_queued :: (now: bool) {
    queued: Queued;
    ones: [QUEUED_FILES] Queued_One;

    // Longer than what is written inline, so that epoll and kqueue hand it to a worker.
    queued.data = NewArray(256 * 1024, u8);
    defer array_free(queued.data);

    for *queued.data it.* = #char "a";

    Io.add(*queued.done, QUEUED_FILES);

    for *ones {
        it.* = .{ *queued, it_index };

        error: Io.Io_Error;
        queued.files[it_index], error = Io.open_file(tprint("%.%", CLOSED_PATH, it_index), .WRITE);
        assert(error == .NONE, "%", error);

        Io.spawn((one: *Queued_One) {
            _, one.queued.errors[one.index] = Io.write_at(*one.queued.files[one.index], cast(string) one.queued.data, 0);
            Io.done(*one.queued.done);
        }, it);
    }

    Io.yield();

    for *queued.files Io.close(it, now = now);

    next: [QUEUED_FILES] Io.Io_File;

    for *next {
        error: Io.Io_Error;
        it.*, error = Io.open_file(tprint("%.next.%", CLOSED_PATH, it_index), .WRITE);
        assert(error == .NONE, "%", error);
    }

    Io.wait(*queued.done);

    // Whatever was still being written is over once a later write on the same workers is.
    Io.sleep(50);

    for *next {
        size, _ := Io.file_size(it);

        assert(size == 0, "the file opened next got % bytes of another file's write", size);
        Io.close(it);
    }

    for queued.errors assert(it == .NONE || it == .CLOSED, "a write queued before close ended with %", it);

    for 0..QUEUED_FILES - 1 {
        file_delete(tprint("%.%", CLOSED_PATH, it));
        file_delete(tprint("%.next.%", CLOSED_PATH, it));
    }
}

// A stream built from the system's number (one another library opened, say) works like any
// other, whatever had the number before.
closed_adopted :: () {
    pair := make_pair();
    adopted: Io.Tcp_Stream;

    adopted.handle.fd = pair.client.handle.fd;
    adopted.handle.kind = .SOCKET;

    _, error := Io.write(adopted, "hello");

    assert(error == .NONE, "%", error);

    buffer: [8] u8;
    count, read_error := Io.read(pair.server, buffer);

    assert(read_error == .NONE && count == 5);

    // Closing it closes every copy made by Extensions/Io as well.
    assert(Io.close(adopted) == .NONE);
    _, error = Io.write(pair.client, "hello");
    assert(error == .CLOSED, "%", error);
    Io.close(pair.server);
    Io.close(pair.listener);
}

// A close on another thread closes the handle here too.
closed_elsewhere :: () {
    pair := make_pair();

    thread: Thread;

    thread_init(*thread, (thread: *Thread) -> s64 {
        Io.io_run((stream: *Io.Tcp_Stream) {
            assert(Io.close(stream.*) == .NONE);
        }, cast(*Io.Tcp_Stream) thread.data);

        return 0;
    });

    thread.data = *pair.server;

    thread_start(*thread);
    assert(thread_is_done(*thread, -1));
    thread_deinit(*thread);

    buffer: [8] u8;
    _, error := Io.read(pair.server, buffer);

    assert(error == .CLOSED, "%", error);
    Io.close(pair.client);
    Io.close(pair.listener);
}

// The number of a socket closed on another thread comes back as a new socket, and this scheduler waits on that one
// as on any new socket, whatever it remembers of the old.
reused_after_closed_elsewhere :: () {
    listener, listen_error := Io.tcp_listen("127.0.0.1:0");

    assert(listen_error == .NONE);

    address, _ := Io.local_address(listener);

    for 1..3 {
        client, server: Io.Tcp_Stream;
        connected, accepted: Io.Io_Error;

        Io.with_deadline(5000, #code {
            client, connected = Io.connect(address);
            server, accepted = Io.accept(listener);
        });

        assert(connected == .NONE && accepted == .NONE, "round %: % %", it, connected, accepted);

        // A read that has to wait puts the socket in the scheduler's books.
        Io.spawn((client: *Io.Tcp_Stream) {
            Io.sleep(5);
            Io.write(client.*, "a");
        }, *client);

        buffer: [8] u8;
        count: s64;
        error: Io.Io_Error;

        Io.with_deadline(5000, #code {
            count, error = Io.read(server, buffer);
        });

        assert(error == .NONE && count == 1, "round %: % %", it, count, error);

        both := Pair_Of_Streams.{ client, server };
        thread: Thread;

        thread_init(*thread, (thread: *Thread) -> s64 {
            Io.io_run((both: *Pair_Of_Streams) {
                Io.close(both.client);
                Io.close(both.server);
            }, cast(*Pair_Of_Streams) thread.data);

            return 0;
        });

        thread.data = *both;

        thread_start(*thread);
        assert(thread_is_done(*thread, -1));
        thread_deinit(*thread);
    }

    Io.close(listener);
}

Pair_Of_Streams :: struct {
    client: Io.Tcp_Stream;
    server: Io.Tcp_Stream;
}

test_closed_handles :: () {
    reused_after_closed_elsewhere();
    closed_listeners();
    closed_streams();
    closed_while_waiting();
    closed_with_writes_queued(true);
    closed_with_writes_queued(false);
    closed_adopted();
    closed_elsewhere();
    closed_files();
    file_delete(CLOSED_PATH);
}
