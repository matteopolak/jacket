// The transport the language server and the debug adapter share: a child process that is spoken to in
// `Content-Length` framed messages. A writer thread waits for room in the child's input, and `poll` reads
// without waiting, so the UI thread never blocks. No UI dependency.
#import "Basic";
#import "String";
#import "Process";
#import "Thread";
Tree :: #import "Extensions/Json";

Stream :: struct {
    process: Process; // address must remain stable until stop
    running: bool;
    failed: bool;
    closed: bool; // the child closed its output; what it sent before is still in `input`
    writer: Thread;
    mutex: Mutex;
    outgoing: [..] string;
    queued_bytes: int;
    stopping: bool;
    writer_failed: bool;
    input: [..] u8;
    taken: int; // bytes at the front of `input` that are of messages already handed out
    errors: [..] u8; // the last `KEPT_ERRORS` bytes the child wrote to its error stream
}

MAX_MESSAGE :: 8 * 1024 * 1024;

KEPT_ERRORS :: 4096;

// Start `command` (the program and its arguments) in `directory`.
start :: (stream: *Stream, command: [] string, directory: string) -> bool {
    stream.running = create_process(*stream.process, ..command, working_directory = directory, capture_and_return_output = true);

    if !stream.running return false;

    init(*stream.mutex);

    if !thread_init(*stream.writer, write_packets) {
        destroy(*stream.mutex);
        kill_process(*stream.process);
        deinit(*stream.process);
        stream.running = false;

        return false;
    }

    stream.writer.data = stream;
    thread_start(*stream.writer);

    return true;
}

// Queue one message with this body.
write :: (stream: *Stream, body: string) {
    if !stream.running || stream.failed return;

    packet := tprint("Content-Length: %\r\n\r\n%", body.count, body);

    lock(*stream.mutex);
    defer unlock(*stream.mutex);

    if stream.queued_bytes + packet.count > MAX_MESSAGE * 2 {
        stream.writer_failed = true;
        return;
    }

    array_add(*stream.outgoing, copy_string(packet));
    stream.queued_bytes += packet.count;
}

// Read what the child has written, a bounded amount of it; drain stderr too so logging cannot fill the
// child's pipe.
poll :: (stream: *Stream) {
    if !stream.running || stream.failed return;

    lock(*stream.mutex);
    if stream.writer_failed stream.failed = true;

    unlock(*stream.mutex);

    // Once for all the messages taken, not once for each: a backlog is many of them.
    drop_front(*stream.input, stream.taken);
    stream.taken = 0;

    output: [16384] u8;
    errors: [4096] u8;

    for 0..7 {
        ok, count, error_count := read_from_process(*stream.process, output, errors, 0);

        if !ok {
            stream.failed = true;
            return;
        }

        for 0..count - 1 array_add(*stream.input, output[it]);
        for 0..error_count - 1 array_add(*stream.errors, errors[it]);

        drop_front(*stream.errors, stream.errors.count - KEPT_ERRORS);

        if stream.input.count > MAX_MESSAGE + 8192 {
            stream.failed = true;
            return;
        }

        if count == 0 && error_count == 0 break;
    }

    if stream.process.output.eof stream.closed = true;
}

// Returns an owned body, or empty until complete. Bad/oversize frames fail closed.
take_frame :: (stream: *Stream) -> string {
    text := string.{ stream.input.count - stream.taken, stream.input.data + stream.taken };
    split := find_index_from_left(text, "\r\n\r\n");

    if split < 0 {
        if text.count > 8192 stream.failed = true;
        return "";
    }

    if split > 8192 {
        stream.failed = true;
        return "";
    }

    length := -1;
    start := 0;

    while start < split {
        end := find_index_from_left(slice(text, start, split + 2 - start), "\r\n");
        if end < 0 {
            stream.failed = true;
            return "";
        }

        header := slice(text, start, end);
        if header.count >= 15 && equal_nocase(slice(header, 0, 15), "Content-Length:") {
            if length >= 0 {
                stream.failed = true;
                return "";
            }

            length = 0;
            digits := false;

            for slice(header, 15, header.count - 15) {
                if it == 32 && !digits continue;

                if it < 48 || it > 57 {
                    stream.failed = true;
                    return "";
                }

                digits = true;
                length = length * 10 + it - 48;
                if length > MAX_MESSAGE {
                    stream.failed = true;
                    return "";
                }
            }

            if !digits {
                stream.failed = true;
                return "";
            }
        }

        start += end + 2;
    }

    if length <= 0 {
        stream.failed = true;
        return "";
    }

    count := split + 4 + length;
    if text.count < count return "";

    result := copy_string(slice(text, split + 4, length));

    stream.taken += count;

    if stream.taken == stream.input.count {
        stream.input.count = 0;
        stream.taken = 0;
    }

    return result;
}

// Takes the first `count` bytes out of `bytes`, if it is more than none: all of them when there are no more.
drop_front :: (bytes: *[..] u8, count: int) {
    if count <= 0 return;

    kept := max(bytes.count - count, 0);
    at := 0;

    // In pieces no longer than the gap, which therefore do not overlap where they go.
    while at < kept {
        piece := min(count, kept - at);

        memcpy(bytes.data + at, bytes.data + count + at, piece);
        at += piece;
    }

    bytes.count = kept;
}

// Whether the child has not ended yet, without waiting.
alive :: (stream: *Stream) -> bool {
    if !stream.running return false;

    ok, result := get_process_result(*stream.process, 0);

    return ok && result.type == .STILL_RUNNING;
}

// Kill the child, join the writer and release everything. The stream is as new afterwards.
stop :: (stream: *Stream) {
    if stream.running {
        lock(*stream.mutex);
        stream.stopping = true;
        unlock(*stream.mutex);
        kill_process(*stream.process);
        thread_is_done(*stream.writer, -1);
        thread_deinit(*stream.writer);
        destroy(*stream.mutex);
        deinit(*stream.process);
    }

    for stream.outgoing free(it);

    array_free(stream.outgoing);
    array_free(stream.input);
    array_free(stream.errors);
    stream.* = .{};
}

// --- JSON ---

quote :: (text: string) -> string {
    value := Tree.to_json(text);
    defer free(value);
    return copy_string(value,, temp);
}

get :: (value: *Tree.Json_Value, name: string) -> *Tree.Json_Value {
    if !value return null;
    return Tree.get(value, name);
}

number :: (value: *Tree.Json_Value) -> int {
    if !value return 0;
    n, _ := Tree.as_s64(value);
    return n;
}

text :: (value: *Tree.Json_Value) -> string {
    if !value || value.kind != .STRING return "";
    return value.text;
}

flag :: (value: *Tree.Json_Value) -> bool {
    return value != null && value.kind == .BOOL && value.boolean;
}

#scope_file

// Only the writer thread can wait on pipe capacity. UI reads use timeout zero.
write_packets :: (thread: *Thread) -> s64 {
    stream := cast(*Stream) thread.data;

    while true {
        packet: string;

        lock(*stream.mutex);
        stop := stream.stopping;
        if !stop && stream.outgoing.count {
            packet = stream.outgoing[0];
            array_ordered_remove_by_index(*stream.outgoing, 0);
            stream.queued_bytes -= packet.count;
        }

        unlock(*stream.mutex);
        if stop break;

        if !packet.count {
            sleep_milliseconds(2);
            continue;
        }

        at := 0;
        while at < packet.count {
            ok, count := write_to_process(*stream.process, .{ packet.count - at, packet.data + at });
            if !ok || count <= 0 {
                lock(*stream.mutex);
                stream.writer_failed = true;
                unlock(*stream.mutex);
                break;
            }

            at += count;
        }

        free(packet);
    }

    return 0;
}
