// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// In-memory pipes (Io.make_pipe): bytes in order between two fibers, end of stream, half close,
// closing under a waiting reader, deadlines, cancellation and a transfer big enough to make the
// buffer compact. Nothing here touches the network.
#import "Basic";
#import "Overwriting_Allocator";
Io :: #import "Extensions/Io";

pattern :: (position: int) -> u8 {
    return cast(u8) ((position * 7 + position / 251) & 0xff);
}

// Echoes everything it reads, upper-cased, until the other end closes.
shout :: (end: *Io.Pipe_Stream) {
    buffer: [64] u8;

    while true {
        count, error := Io.read(end, buffer);

        if error != .NONE || count == 0 break;

        for 0..count - 1 {
            if buffer[it] >= #char "a" && buffer[it] <= #char "z" buffer[it] -= 32;
        }

        Io.write(end, ([] u8).{ count, buffer.data });
    }

    Io.close(end);
}

test_echo :: () {
    near, far := Io.make_pipe();

    Io.spawn(shout, far);

    buffer: [16] u8;

    Io.write(near, "ping");

    count, error := Io.read(near, buffer);

    assert(error == .NONE && count == 4 && string.{ count, buffer.data } == "PING", "echo: % %", count, error);

    // Two writes before the other side runs again arrive as one stream.
    Io.write(near, "ab");
    Io.write(near, "cd");

    count, error = Io.read_full(near, .{ 4, buffer.data });

    assert(error == .NONE && count == 4 && string.{ count, buffer.data } == "ABCD", "ordered: %", string.{ count, buffer.data });

    Io.close(near);
}

test_end_of_stream :: () {
    near, far := Io.make_pipe();

    Io.write(near, "last words");
    Io.close(near);

    buffer: [4] u8;
    text: [..] u8;

    while true {
        count, error := Io.read(far, buffer);

        assert(error == .NONE, "read after the peer closed: %", error);

        if count == 0 break;

        for 0..count - 1 array_add(*text, buffer[it]);
    }

    assert(string.{ text.count, text.data } == "last words", "bytes sent before the close are read first: %", string.{ text.count, text.data });

    count, error := Io.read(far, buffer);

    assert(count == 0 && error == .NONE, "the end stays the end");

    _, write_error := Io.write(far, "late");

    assert(write_error == .BROKEN_PIPE, "writing to a closed peer: %", write_error);

    Io.close(far);
}

test_half_close :: () {
    near, far := Io.make_pipe();

    Io.write(near, "request");
    Io.shutdown_write(near);

    buffer: [32] u8;

    count, error := Io.read(far, buffer);

    assert(count == 7 && error == .NONE, "the data before the shutdown");

    count, error = Io.read(far, buffer);

    assert(count == 0 && error == .NONE, "then the end");

    // The other direction still works.
    Io.write(far, "response");

    count, error = Io.read(near, buffer);

    assert(count == 8 && string.{ count, buffer.data } == "response", "the shut end can still read");

    _, write_error := Io.write(near, "more");

    assert(write_error == .BROKEN_PIPE, "writing after shutdown_write: %", write_error);

    Io.close(near);
    Io.close(far);
}

Closer :: struct {
    end: *Io.Pipe_Stream;
    error: Io.Io_Error;
    count: s64;
    finished: bool;
}

read_once :: (closer: *Closer) {
    buffer: [8] u8;

    closer.count, closer.error = Io.read(closer.end, buffer);
    closer.finished = true;
}

test_close_wakes_reader :: () {
    near, far := Io.make_pipe();

    // Its own end closed under a waiting read: CLOSED.
    mine: Closer;

    mine.end = near;

    Io.spawn(read_once, *mine);
    Io.sleep(5);

    assert(!mine.finished, "the read waits");

    Io.close(near);
    Io.sleep(5);

    assert(mine.finished && mine.error == .CLOSED, "closing the end under a read: %", mine.error);

    // The other end closed under a waiting read: the end of the stream.
    near, far = Io.make_pipe();

    theirs: Closer;

    theirs.end = far;

    Io.spawn(read_once, *theirs);
    Io.sleep(5);

    assert(!theirs.finished, "the read waits");

    Io.close(near);
    Io.sleep(5);

    assert(theirs.finished && theirs.error == .NONE && theirs.count == 0, "the other end closing is the end of the stream: % %", theirs.error, theirs.count);

    Io.close(far);
}

Ticker :: struct {
    end: *Io.Pipe_Stream;
    read: Io.Io_Error;
    write: Io.Io_Error;
}

// Looks only at the pipe's errors, as a loop may: after a cancel every sleep returns at once.
tick :: (ticker: *Ticker) {
    for 1..100_000 {
        _, ticker.write = Io.write(ticker.end, "tick");
        if ticker.write != .NONE break;

        Io.sleep(1);
    }

    buffer: [4] u8;

    _, ticker.read = Io.read(ticker.end, buffer);
}

test_cancel_without_a_wait :: () {
    near, far := Io.make_pipe();
    ticker := Ticker.{ end = far };

    // There are bytes for the canceled fiber to read too.
    Io.write(near, "reply");
    handle := Io.spawn(tick, *ticker);

    Io.sleep(5);
    Io.cancel(handle);
    Io.sleep(5);

    assert(ticker.write == .CANCELED && ticker.read == .CANCELED, "a canceled fiber's pipe: % %", ticker.write, ticker.read);

    Io.close(near);
    Io.close(far);
}

test_deadline_and_cancel :: () {
    near, far := Io.make_pipe();

    buffer: [8] u8;

    started := to_milliseconds(current_time_monotonic());

    count: s64;
    error: Io.Io_Error;

    Io.with_deadline(30, #code {
        count, error = Io.read(far, buffer);
    });

    elapsed := to_milliseconds(current_time_monotonic()) - started;

    assert(error == .TIMED_OUT && count == 0 && elapsed >= 25, "a read past its deadline: % after % ms", error, elapsed);

    // The timed-out reader left the wait list: a later write and read are normal.
    Io.write(near, "ok");

    count, error = Io.read(far, buffer);

    assert(error == .NONE && count == 2, "the pipe still works after a timeout");

    // A canceled reader returns .CANCELED.
    waiting: Closer;

    waiting.end = far;

    handle := Io.spawn(read_once, *waiting);

    Io.sleep(5);
    Io.cancel(handle);
    Io.sleep(5);

    assert(waiting.finished && waiting.error == .CANCELED, "a canceled read: %", waiting.error);

    Io.write(near, "x");

    count, error = Io.read(far, buffer);

    assert(error == .NONE && count == 1, "the pipe still works after a cancel");

    Io.close(near);
    Io.close(far);
}

// Both ends are closed after a write woke the reader and before it runs: it still returns `.CLOSED`,
// so the pipe's memory outlives the second `close`. The allocator overwrites what is freed.
test_both_closed_before_the_reader_runs :: () {
    // Zeroes, so that a `closed` flag read from freed memory reads as open.
    poisoning := get_overwriting_allocator(overwrite_byte = 0);
    near, far: *Io.Pipe_Stream;

    {
        push_allocator(poisoning);
        near, far = Io.make_pipe();
    }

    reader: Closer;

    reader.end = far;

    Io.spawn(read_once, *reader);
    Io.sleep(5);

    Io.write(near, "x");
    Io.close(near);
    Io.close(far);
    Io.sleep(5);

    assert(reader.finished && reader.error == .CLOSED, "a read on a closed pipe: % %", reader.error, reader.count);
}

Timed_Reader :: struct {
    end: *Io.Pipe_Stream;
    group: *Io.Wait_Group;
    count: s64 = 0;
    error: Io.Io_Error = .NONE;
}

timed_reader :: (reader: *Timed_Reader) {
    buffer: [8] u8;

    Io.with_deadline(30, #code {
        reader.count, reader.error = Io.read(reader.end, buffer);
    });

    Io.done(reader.group);
}

Late_Writer :: struct {
    end: *Io.Pipe_Stream;
    group: *Io.Wait_Group;
}

// Wakes up after a short sleep, and so before the reader's deadline.
late_writer :: (writer: *Late_Writer) {
    Io.sleep(10);
    Io.write(writer.end, "x");
    Io.done(writer.group);
}

// Keeps the thread busy for longer than both limits, without yielding.
hog :: (group: *Io.Wait_Group) {
    until := to_milliseconds(current_time_monotonic()) + 60;

    while to_milliseconds(current_time_monotonic()) < until {}

    Io.done(group);
}

// A reader whose deadline has passed is ready to run but not yet running; a write that lands in
// between must not wake it a second time. Here the writer's sleep and the reader's limit both end
// while one fiber keeps the thread busy, so the scheduler makes both ready in one step, the
// writer first.
test_write_between_deadline_and_wakeup :: () {
    near, far := Io.make_pipe();

    group: Io.Wait_Group;

    Io.add(*group, 3);

    reader := Timed_Reader.{ end = far, group = *group };
    writer := Late_Writer.{ near, *group };

    Io.spawn(timed_reader, *reader);
    Io.spawn(late_writer, *writer);
    Io.spawn(hog, *group);

    Io.wait(*group);

    assert(reader.error == .TIMED_OUT && reader.count == 0, "the reader timed out: % %", reader.error, reader.count);

    // The byte is still there for the next read.
    buffer: [8] u8;

    count, error := Io.read(far, buffer);

    assert(error == .NONE && count == 1, "the write was kept: % %", error, count);

    Io.close(near);
    Io.close(far);
}

Sender :: struct {
    end: *Io.Pipe_Stream;
    total: int;
}

send_pattern :: (sender: *Sender) {
    block: [1000] u8;
    position := 0;

    while position < sender.total {
        size := min(1000, sender.total - position);

        for 0..size - 1 block[it] = pattern(position + it);

        Io.write(sender.end, ([] u8).{ size, block.data });
        Io.yield();

        position += size;
    }

    Io.close(sender.end);
}

test_large_transfer :: () {
    near, far := Io.make_pipe();

    sender := Sender.{ far, 400_000 };

    Io.spawn(send_pattern, *sender);

    buffer: [333] u8;
    position := 0;

    while true {
        count, error := Io.read(near, buffer);

        assert(error == .NONE, "large read: %", error);

        if count == 0 break;

        for 0..count - 1 {
            assert(buffer[it] == pattern(position + it), "byte % differs", position + it);
        }

        position += count;
    }

    assert(position == 400_000, "all bytes arrive: %", position);

    Io.close(near);
}

test_read_full_stops_at_the_end :: () {
    near, far := Io.make_pipe();

    Io.write(near, "abc");
    Io.close(near);

    buffer: [8] u8;

    count, error := Io.read_full(far, buffer);

    assert(count == 3 && error == .END_OF_FILE, "read_full at the end: % %", count, error);

    Io.close(far);
}

test_all :: () {
    assert(Io.in_scheduler(), "inside io_run");

    test_echo();
    test_end_of_stream();
    test_half_close();
    test_close_wakes_reader();
    test_both_closed_before_the_reader_runs();
    test_deadline_and_cancel();
    test_cancel_without_a_wait();
    test_write_between_deadline_and_wakeup();
    test_large_transfer();
    test_read_full_stops_at_the_end();
}

main :: () {
    assert(!Io.in_scheduler(), "outside io_run");

    Io.io_run(test_all);

    assert(!Io.in_scheduler(), "after io_run");

    print("ok\n");
}

//= exit 0
