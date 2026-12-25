// test: skip_on(.WASM, reason = "native HTTP/2 scheduler")
// The connection's window counts the bytes nobody has taken yet, whichever stream holds them.
#load "../module.jai";

CHUNK :: 16 * 1024;

// The bytes of connection window the queued frames give back. Empties the queue.
credit :: (conn: *H2_Conn) -> s64 {
    total := 0;
    at := 0;

    while at < conn.out.count {
        header := h2_decode_header(.{ H2_FRAME_HEADER_SIZE, conn.out.data + at });

        if header.type == .WINDOW_UPDATE && header.stream == 0
            total += h2_read_u32(.{ 4, conn.out.data + at + H2_FRAME_HEADER_SIZE }, 0);

        at += H2_FRAME_HEADER_SIZE + header.length;
    }

    conn.out.count = 0;

    return total;
}

main :: () {
    entry :: (_: *void) {
        conn: H2_Conn;
        streams: [3] H2_Stream;

        conn.role = .CLIENT;
        conn.next_stream = 7;
        conn.local.initial_window_size = 1 << 20;
        conn.recv_window = 5 * CHUNK;

        defer {
            array_reset(*conn.streams);
            array_reset(*conn.out);
        }

        for *streams {
            it.id = cast(u32) (it_index * 2 + 1);
            it.conn = *conn;
            it.has_head = true;
            it.refs = 2;
            it.recv_window = 1 << 20;
            array_add(*conn.streams, it);
        }

        bytes: [CHUNK] u8;
        order := u32.[1, 1, 3, 3, 5];

        for order {
            assert(h2_on_data(*conn, .{ length = CHUNK, type = .DATA, stream = it }, bytes) == .NO_ERROR);
        }

        // Nobody has taken anything: there is no room for more.
        assert(credit(*conn) == 0, "room was given back for bytes that still wait");
        assert(conn.recv_window == 0);

        // A reader gives back what it takes, also in parts.
        h2_consumed(*streams[0], CHUNK / 2);
        h2_consumed(*streams[0], CHUNK / 2);
        assert(credit(*conn) == CHUNK && conn.recv_window == CHUNK);

        // So does a stream that is reset, and one its user drops, for what was left, and only once.
        h2_reset_stream(*conn, *streams[1], .CANCEL);
        h2_consumed(*streams[1], CHUNK);
        assert(credit(*conn) == 2 * CHUNK && conn.recv_window == 3 * CHUNK);

        h2_stream_release(*streams[0]);
        h2_stream_release(*streams[2]);
        assert(credit(*conn) == 0);

        // Bytes of a stream that is gone are nobody's to take.
        assert(h2_on_data(*conn, .{ length = CHUNK, type = .DATA, stream = 3 }, bytes) == .NO_ERROR);
        assert(credit(*conn) == CHUNK && conn.recv_window == 3 * CHUNK);

        // A peer that sends past the window breaks the protocol.
        for 1..3 assert(h2_on_data(*conn, .{ length = CHUNK, type = .DATA, stream = 5 }, bytes) == .NO_ERROR);

        assert(h2_on_data(*conn, .{ length = CHUNK, type = .DATA, stream = 5 }, bytes) == .FLOW_CONTROL_ERROR);
    }

    Io.io_run(entry, null);
}

//= exit 0
