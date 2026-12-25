// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// The client against a scripted server on a local socket: no PostgreSQL needed. After a normal
// startup, each case answers one query with a reply that is valid, cut short at every byte,
// interleaved with unsolicited messages, or mutated from a seed. The client must give the right
// values for a valid reply and an error (never a crash or a hang) for a broken one. Every column
// type is decoded, so the mutations reach the binary codecs.
#import "Basic";
Io :: #import "Extensions/Io";
Pg :: #import "Extensions/Postgres";

MUTATIONS :: 400;

// What the server sends for the next connection, after the startup.
reply: [..] u8;
port: u16;
notices := 0;

main :: () {
    Io.io_run(() {
        listener, error := Io.tcp_listen("127.0.0.1:0");

        assert(error == .NONE, "listen");

        address := Io.local_address(listener);

        port = address.port;

        Io.spawn(serve, listener);

        valid := valid_reply();

        // The valid reply decodes to the values it holds.
        set_reply(valid);
        result, query_error := run_query();

        assert(query_error.kind == .NONE, Pg.error_text(query_error));
        check_values(*result);
        Pg.free(*result);

        // Unsolicited messages between the others change nothing.
        noisy: [..] u8;
        noisy.allocator = temp;
        unsolicited(*noisy);
        array_add(*noisy, ..valid);
        set_reply(noisy);
        result, query_error = run_query();
        assert(query_error.kind == .NONE, Pg.error_text(query_error));
        assert(notices == 1, "the notice should reach on_notice");
        check_values(*result);
        Pg.free(*result);

        // Cut short at every byte, then the connection closes: an error each time.
        for cut: 0..valid.count - 1 {
            set_reply(array_view(valid, 0, cut));
            result, query_error = run_query();
            assert(query_error.kind != .NONE, tprint("a reply cut at % of % bytes was accepted", cut, valid.count));
            Pg.free(*result);
        }

        // Mutated replies: any outcome but a crash or a hang.
        state: u64 = 0x5EED;
        failed := 0;

        for 1..MUTATIONS {
            mutated: [..] u8;
            mutated.allocator = temp;
            array_add(*mutated, ..valid);
            mutate(*state, *mutated);
            set_reply(mutated);

            result, query_error = run_query();
            if query_error.kind != .NONE failed += 1;
            else decode_all(*result);

            Pg.free(*result);
            reset_temporary_storage();
        }

        assert(failed > 0, "no mutation was rejected");

        // A binary array whose header claims more elements than its bytes can hold is an error,
        // without allocating room for them first.
        // The result keeps the allocator the query ran with, and decodes with it.
        set_reply(huge_array_reply());
        values: [] s32;
        get_error: Pg.Pg_Error;

        {
            parent = context.allocator;
            push_allocator(small_allocations, null);
            result, query_error = run_query();
            assert(query_error.kind == .NONE, Pg.error_text(query_error));
            values, get_error = Pg.get(*result, 0, 0, [] s32);
        }

        assert(get_error.kind != .NONE, "an array of 2^31 - 1 elements in 20 bytes was read");
        Pg.free(*result);

        Io.close(listener);
        test_scram_exchange_order();
        test_message_length_is_not_trusted();
        test_prefer_goes_on_without_tls();
        test_cancel_has_a_deadline();
        test_pool_closed_under_a_waiter();
        test_timed_out_health_check_wakes_a_waiter();
        print("ok\n");
    });
}

set_reply :: (bytes: [] u8) {
    array_reset_keeping_memory(*reply);
    array_add(*reply, ..bytes);
}

run_query :: () -> Pg.Result, Pg.Pg_Error {
    config, config_error := Pg.parse_config(tprint("postgres://fake@127.0.0.1:%/fake?sslmode=disable&connect_timeout=5", port));

    assert(config_error.kind == .NONE, Pg.error_text(config_error));
    defer Pg.free(*config);

    config.on_notice = (c: *Pg.Connection, notice: *Pg.Pg_Error) {
        notices += 1;
    };

    db, error := Pg.connect(config);
    if error.kind != .NONE return .{}, error;

    defer Pg.close(db, now = true);

    result: Pg.Result;

    // A reply that leaves the client waiting would hang: the server closes, so it must not.
    Io.with_deadline(5_000, #code {
        result, error = Pg.query_binary(db, "select the columns");
    });

    assert(error.kind != .TIMED_OUT, "the client hung on a broken reply");

    return result, error;
}

COLUMNS :: Column.[
    .{ "i8", 20 },
    .{ "t", 25 },
    .{ "b", 16 },
    .{ "f8", 701 },
    .{ "n", 1700 },
    .{ "ts", 1184 },
    .{ "u", 2950 },
    .{ "by", 17 },
    .{ "a", 1007 }, // int4[]
    .{ "j", 3802 },
    .{ "nul", 25 },
];

Column :: struct {
    name: string;
    oid: u32;
}

check_values :: (result: *Pg.Result) {
    assert(result.row_count == 1, "one row");

    i8, e1 := Pg.get(result, 0, 0, s64);
    t, e2 := Pg.get(result, 0, 1, string);
    b, e3 := Pg.get(result, 0, 2, bool);
    f8, e4 := Pg.get(result, 0, 3, float64);
    n, e5 := Pg.get(result, 0, 4, Pg.Numeric);
    ts, e6 := Pg.get(result, 0, 5, Pg.Timestamp);
    u, e7 := Pg.get(result, 0, 6, Pg.Sql_Uuid);
    by, e8 := Pg.get(result, 0, 7, [] u8);
    a, e9 := Pg.get(result, 0, 8, [] s32);
    j, e10 := Pg.get(result, 0, 9, Pg.Json_Raw);
    nul, e11 := Pg.get(result, 0, 10, Pg.Nullable(string));

    for Pg.Pg_Error.[e1, e2, e3, e4, e5, e6, e7, e8, e9, e10, e11] assert(it.kind == .NONE, tprint("column %: %", it_index, Pg.error_text(it)));

    assert(i8 == -42 && t == "héllo" && b && f8 == 2.5, "scalars");
    assert(n.text == "12.5", n.text);
    assert(Pg.unix_microseconds(ts) == 1_000_000, "timestamp");
    assert(Pg.uuid_text(u) == "00112233-4455-6677-8899-aabbccddeeff", Pg.uuid_text(u));
    assert(by.count == 3 && by[0] == 0 && by[2] == 0xFF, "bytea");
    assert(a.count == 2 && a[0] == 7 && a[1] == -1, "int4[]");
    assert(j.text == "{\"k\": 1}", j.text);
    assert(nul.null, "null");
}

// Every column read as its type, whatever the bytes became.
decode_all :: (result: *Pg.Result) {
    for row: 0..result.row_count - 1 {
        Pg.get(result, row, 0, s64);
        Pg.get(result, row, 1, string);
        Pg.get(result, row, 2, bool);
        Pg.get(result, row, 3, float64);
        Pg.get(result, row, 4, Pg.Numeric);
        Pg.get(result, row, 5, Pg.Timestamp);
        Pg.get(result, row, 6, Pg.Sql_Uuid);
        Pg.get(result, row, 7, [] u8);
        Pg.get(result, row, 8, [] s32);
        Pg.get(result, row, 9, Pg.Json_Raw);
        Pg.get(result, row, 10, Pg.Nullable(string));
    }
}

// ParseComplete, BindComplete, RowDescription, one DataRow, CommandComplete, ReadyForQuery.
valid_reply :: () -> [] u8 {
    out: [..] u8;

    message(*out, #char "1", .[]);
    message(*out, #char "2", .[]);

    body: [..] u8;
    body.allocator = temp;
    put16(*body, COLUMNS.count);

    for COLUMNS {
        put_cstring(*body, it.name);
        put32(*body, 0); // table
        put16(*body, 0); // column
        put32(*body, it.oid);
        put16(*body, -1); // size
        put32(*body, -1); // modifier
        put16(*body, 1); // binary
    }

    message(*out, #char "T", body);

    array_reset(*body);
    put16(*body, COLUMNS.count);

    value(*body, -42);
    value_bytes(*body, cast([] u8) "héllo");
    value_bytes(*body, .[1]);
    half: float64 = 2.5;

    value(*body, (cast(*s64) *half).*);

    numeric: [..] u8;
    numeric.allocator = temp;
    for s16.[2, 0, 0, 1, 12, 5000] put16(*numeric, it); // 2 digits, weight 0, positive, scale 1: 12.5

    value_bytes(*body, numeric);

    value(*body, 1_000_000 - 946_684_800_000_000); // microseconds since 2000-01-01
    value_bytes(*body, .[0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
    value_bytes(*body, .[0, 1, 0xFF]);

    array_value: [..] u8;
    array_value.allocator = temp;
    for s32.[1, 0, 23, 2, 1] put32(*array_value, it); // one dimension, no nulls, int4, 2 items from 1

    for s32.[7, -1] {
        put32(*array_value, 4);
        put32(*array_value, it);
    }

    value_bytes(*body, array_value);

    jsonb: [..] u8;
    jsonb.allocator = temp;
    array_add(*jsonb, 1); // jsonb version
    array_add(*jsonb, ..cast([] u8) "{\"k\": 1}");
    value_bytes(*body, jsonb);

    put32(*body, -1); // null

    message(*out, #char "D", body);

    array_reset(*body);
    put_cstring(*body, "SELECT 1");
    message(*out, #char "C", body);
    message(*out, #char "Z", .[#char "I"]);

    return out;
}

// One int4[] column whose value claims 2^31 - 1 elements and holds none.
huge_array_reply :: () -> [] u8 {
    out: [..] u8;
    out.allocator = temp;

    message(*out, #char "1", .[]);
    message(*out, #char "2", .[]);

    body: [..] u8;
    body.allocator = temp;
    put16(*body, 1);
    put_cstring(*body, "a");
    put32(*body, 0);
    put16(*body, 0);
    put32(*body, 1007);
    put16(*body, -1);
    put32(*body, -1);
    put16(*body, 1);
    message(*out, #char "T", body);

    array_reset(*body);
    put16(*body, 1);
    array_value: [..] u8;
    array_value.allocator = temp;
    for s64.[1, 0, 23, 0x7FFF_FFFF, 1] put32(*array_value, it);

    value_bytes(*body, array_value);
    message(*out, #char "D", body);

    array_reset(*body);
    put_cstring(*body, "SELECT 1");
    message(*out, #char "C", body);
    message(*out, #char "Z", .[#char "I"]);

    return out;
}

// What the login server answers, in turn: the startup message, then each message the client sends.
login_replies: [..][] u8;
login_messages := 0; // how many messages the client sent after the startup

// A server that asks for SCRAM and then leaves out or repeats a step never proved it knows the
// password, so the login fails.
test_scram_exchange_order :: () {
    listener, error := Io.tcp_listen("127.0.0.1:0");

    assert(error == .NONE, "listen");

    Io.spawn(serve_login, listener);
    url := tprint("postgres://fake:secret@127.0.0.1:%/fake?sslmode=disable&connect_timeout=5", Io.local_address(listener).port);
    sasl := authentication(10, "SCRAM-SHA-256\0\0");
    // A signature of 32 zero bytes, which nothing but an unfinished exchange would expect.
    signature := authentication(12, "v=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=");

    accepted: [..] u8;
    accepted.allocator = temp;
    array_add(*accepted, ..signature);
    array_add(*accepted, ..authentication(0, ""));
    message(*accepted, #char "Z", .[#char "I"]);

    // The final message without the client's proof ever having been sent.
    refused_login(url, .[sasl, accepted], 1);
    // A cleartext password request in the middle of SCRAM must not get the password.
    refused_login(tprint("%&require_auth=password,scram-sha-256", url), .[sasl, authentication(3, "")], 1);
    // A second start of SCRAM.
    refused_login(url, .[sasl, sasl], 1);

    Io.close(listener);
}

// The length of a message is only a claim: memory is taken for the bytes that arrive.
test_message_length_is_not_trusted :: () {
    listener, error := Io.tcp_listen("127.0.0.1:0");

    assert(error == .NONE, "listen");

    Io.spawn((listener: Io.Tcp_Listener) {
        stream, error := Io.accept(listener);
        if error != .NONE return;

        startup: [512] u8;

        Io.read(stream, startup);
        write_all(stream, .[#char "R", 0x3f, 0xff, 0xff, 0xff, 0, 0, 0, 0]); // almost a gibibyte
        Io.close(stream);
    }, listener);

    config, config_error := Pg.parse_config(tprint("postgres://u@127.0.0.1:%/d?sslmode=disable&connect_timeout=5", Io.local_address(listener).port));

    assert(config_error.kind == .NONE, Pg.error_text(config_error));

    {
        parent = context.allocator;
        push_allocator(small_allocations, null);
        db, connect_error := Pg.connect(config);

        assert(!db && connect_error.kind != .NONE, "a message that never came was accepted");
    }

    Pg.free(*config);
    Io.close(listener);
}

// sslmode=prefer: "first try an SSL connection; if that fails, try a non-SSL connection". The server
// offers TLS and then ends the connection, or answers the handshake with something else.
test_prefer_goes_on_without_tls :: () {
    serve_broken_tls :: (server: *Broken_Tls) {
        while true {
            stream, error := Io.accept(server.listener);
            if error != .NONE return;

            defer Io.close(stream);

            header: [8] u8;
            if !read_exactly(stream, header) continue;

            if read32(array_view(header, 4, 4)) == 80877103 { // SSLRequest
                server.requests += 1;
                write_all(stream, .[#char "S"]);

                hello: [4096] u8;

                Io.read(stream, hello);
                write_all(stream, cast([] u8) server.answer);
                continue;
            }

            rest := NewArray(read32(header) - 8, u8,, temp);
            if !read_exactly(stream, rest) continue;

            server.plain += 1;
            write_all(stream, .[#char "R", 0, 0, 0, 8, 0, 0, 0, 0, #char "Z", 0, 0, 0, 5, #char "I"]);
            Io.read(stream, header);
        }
    }

    for string.["", "this is not a TLS record"] {
        server: Broken_Tls;
        server.answer = it;
        error: Io.Io_Error;
        server.listener, error = Io.tcp_listen("127.0.0.1:0");

        assert(error == .NONE, "listen");
        Io.spawn(serve_broken_tls, *server);

        for mode: string.["prefer", "require"] {
            config, config_error := Pg.parse_config(tprint("postgres://u@127.0.0.1:%/d?sslmode=%&connect_timeout=5", Io.local_address(server.listener).port, mode));

            assert(config_error.kind == .NONE, Pg.error_text(config_error));
            db, connect_error := Pg.connect(config);

            if mode == "prefer" {
                assert(connect_error.kind == .NONE, "prefer did not go on without TLS: %", Pg.error_text(connect_error));
                assert(server.requests == 1 && server.plain == 1, "% TLS and % plain attempts", server.requests, server.plain);
                Pg.close(db);
            } else {
                assert(!db && connect_error.kind != .NONE, "require connected without TLS");
                assert(server.requests == 2 && server.plain == 1, "% TLS and % plain attempts", server.requests, server.plain);
            }

            Pg.free(*config);
        }

        Io.close(server.listener);
        Io.sleep(10); // the server's fiber leaves before its state does
    }
}

Broken_Tls :: struct {
    listener: Io.Tcp_Listener;
    answer: string;
    requests: int;
    plain: int;
}

// Logs in to the login server, which must fail, with `sent` messages from the client after the startup.
refused_login :: (url: string, replies: [][] u8, sent: int) {
    array_reset_keeping_memory(*login_replies);
    array_add(*login_replies, ..replies);
    login_messages = 0;

    config, config_error := Pg.parse_config(url);

    assert(config_error.kind == .NONE, Pg.error_text(config_error));
    defer Pg.free(*config);

    config.allow_cleartext_password = true;
    db, error := Pg.connect(config);

    assert(!db && error.kind == .PROTOCOL, "a broken SCRAM exchange gave % (%)", error.kind, Pg.error_text(error));
    assert(login_messages == sent, "the client sent % messages, not %", login_messages, sent);
}

authentication :: (code: s64, data: string) -> [] u8 {
    body: [..] u8;
    body.allocator = temp;
    put32(*body, code);
    array_add(*body, ..cast([] u8) data);

    out: [..] u8;
    out.allocator = temp;
    message(*out, #char "R", body);

    return out;
}

serve_login :: (listener: Io.Tcp_Listener) {
    while true {
        stream, error := Io.accept(listener);
        if error != .NONE return;

        defer Io.close(stream, now = true);

        header: [4] u8;
        if !read_exactly(stream, header) continue;

        startup := NewArray(read32(header) - 4, u8,, temp);
        if !read_exactly(stream, startup) continue;

        for login_replies {
            if !write_all(stream, it) break;

            type: [1] u8;
            if !read_exactly(stream, type) break;

            length: [4] u8;
            if !read_exactly(stream, length) break;

            body := NewArray(read32(length) - 4, u8,, temp);
            if !read_exactly(stream, body) break;

            if type[0] != #char "X" login_messages += 1;
        }
    }
}

// Passes requests to `parent`, failing the test on one over a mebibyte.
parent: Allocator;

small_allocations :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    if mode == .ALLOCATE || mode == .RESIZE assert(size <= 1024 * 1024, "an allocation of % bytes", size);
    return parent.proc(mode, size, old_size, old_memory, parent.data);
}

// A notice, a notification and a parameter change.
unsolicited :: (out: *[..] u8) {
    body: [..] u8;
    body.allocator = temp;

    for string.["SNOTICE", "VNOTICE", "C00000", "Mjust saying"] put_cstring(*body, it);

    array_add(*body, 0);
    message(out, #char "N", body);

    array_reset(*body);
    put32(*body, 1234);
    put_cstring(*body, "channel");
    put_cstring(*body, "payload");
    message(out, #char "A", body);

    array_reset(*body);
    put_cstring(*body, "application_name");
    put_cstring(*body, "other");
    message(out, #char "S", body);
}

// One to four changes: a flipped bit, a random byte, a length or count set to an edge value, a
// cut, or a duplicated run.
mutate :: (state: *u64, bytes: *[..] u8) {
    for 1..1 + below(state, 4) {
        if bytes.count == 0 return;

        at := below(state, bytes.count);

        if below(state, 6) == {
            case 0; bytes.*[at] ^= cast(u8) (1 << below(state, 8));
            case 1; bytes.*[at] = cast(u8) below(state, 256);
            case 2;
                edges :: u32.[0, 1, 4, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, 0xFFFF];
                edge := edges[below(state, edges.count)];

                for 0..3 if at + it < bytes.count bytes.*[at + it] = cast,trunc(u8) (edge >> (8 * (3 - it)));
            case 3; bytes.count = at;
            case 4;
                run := min(1 + below(state, 16), bytes.count - at);
                copy := array_copy(array_view(bytes.*, at, run),, temp);

                for copy array_insert_at(bytes, it, at + it_index);
            case 5; array_ordered_remove_by_index(bytes, at);
        }
    }
}

below :: (state: *u64, n: s64) -> s64 {
    x := state.*;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    state.* = x;

    return cast(s64) ((x * 0x2545F4914F6CDD1D) % cast(u64) n);
}

// One connection at a time: answer the startup, wait for the query's Sync, send the reply, close.
serve :: (listener: Io.Tcp_Listener) {
    while true {
        stream, error := Io.accept(listener);
        if error != .NONE return;

        answer(stream);
        Io.close(stream, now = true);
    }
}

answer :: (stream: Io.Tcp_Stream) {
    // The startup message: a length, then the rest.
    header: [4] u8;
    if !read_exactly(stream, header) return;

    rest := NewArray(read32(header) - 4, u8,, temp);
    if !read_exactly(stream, rest) return;

    startup: [..] u8;
    startup.allocator = temp;
    message(*startup, #char "R", .[0, 0, 0, 0]); // AuthenticationOk

    body: [..] u8;
    body.allocator = temp;

    for string.["server_version", "17.0", "client_encoding", "UTF8", "standard_conforming_strings", "on", "integer_datetimes", "on", "DateStyle", "ISO, MDY"] put_cstring(*body, it);

    // One ParameterStatus per pair.
    at := 0;
    pair := 0;

    while at < body.count {
        name_end := at;
        while body[name_end] != 0 name_end += 1;

        value_end := name_end + 1;
        while body[value_end] != 0 value_end += 1;

        message(*startup, #char "S", array_view(body, at, value_end + 1 - at));
        at = value_end + 1;
        pair += 1;
    }

    message(*startup, #char "K", .[0, 0, 0, 1, 0, 0, 0, 2]);
    message(*startup, #char "Z", .[#char "I"]);

    if !write_all(stream, startup) return;

    // Read messages up to the Sync.
    while true {
        type: [1] u8;
        if !read_exactly(stream, type) return;

        length: [4] u8;
        if !read_exactly(stream, length) return;

        skipped := NewArray(read32(length) - 4, u8,, temp);
        if !read_exactly(stream, skipped) return;

        if type[0] == #char "S" break;
        if type[0] == #char "X" return;
    }

    write_all(stream, reply);
}

read_exactly :: (stream: Io.Tcp_Stream, buffer: [] u8) -> bool {
    count, error := Io.read_full(stream, buffer);
    return error == .NONE && count == buffer.count;
}

write_all :: (stream: Io.Tcp_Stream, bytes: [] u8) -> bool {
    if !bytes.count return true;

    count, error := Io.write(stream, bytes);
    return error == .NONE && count == bytes.count;
}

message :: (out: *[..] u8, type: u8, body: [] u8) {
    array_add(out, type);
    put32(out, cast(s32) (body.count + 4));
    array_add(out, ..body);
}

value :: (out: *[..] u8, v: s64) {
    put32(out, 8);
    for 0..7 array_add(out, cast,trunc(u8) (v >> (8 * (7 - it))));
}

value_bytes :: (out: *[..] u8, bytes: [] u8) {
    put32(out, cast(s32) bytes.count);
    array_add(out, ..bytes);
}

put16 :: (out: *[..] u8, v: s64) {
    array_add(out, cast,trunc(u8) (v >> 8), cast,trunc(u8) v);
}

put32 :: (out: *[..] u8, v: s64) {
    for 0..3 array_add(out, cast,trunc(u8) (v >> (8 * (3 - it))));
}

put_cstring :: (out: *[..] u8, text: string) {
    array_add(out, ..cast([] u8) text);
    array_add(out, 0);
}

read32 :: (bytes: [] u8) -> s64 {
    return ((cast(s64) bytes[0]) << 24) | ((cast(s64) bytes[1]) << 16) | ((cast(s64) bytes[2]) << 8) | bytes[3];
}

// A server that takes a cancel request and never closes its connection does not hold the caller.
test_cancel_has_a_deadline :: () {
    listener, error := Io.tcp_listen("127.0.0.1:0");

    assert(error == .NONE);

    Io.spawn((listener: Io.Tcp_Listener) {
        // Trust login with a cancel key, then silence on both connections.
        greeting := u8.[#char "R", 0, 0, 0, 8, 0, 0, 0, 0, #char "K", 0, 0, 0, 12, 0, 0, 0, 1, 0, 0, 0, 2, #char "Z", 0, 0, 0, 5, #char "I"];
        startup: [512] u8;

        first, _ := Io.accept(listener);

        Io.read(Io.reader_of(first), startup);
        Io.write(Io.writer_of(first), greeting);

        second, _ := Io.accept(listener);

        Io.read(Io.reader_of(second), startup);
        Io.read(Io.reader_of(first), startup); // until the client closes

        Io.close(second);
        Io.close(first);
    }, listener);

    address, _ := Io.local_address(listener);
    config, parse_error := Pg.parse_config(tprint("postgres://u@127.0.0.1:%/d?sslmode=disable", address.port));

    assert(parse_error.kind == .NONE);

    config.cancel_timeout = 200;

    c, connect_error := Pg.connect(config);

    assert(connect_error.kind == .NONE, Pg.error_text(connect_error));

    Io.with_deadline(5000, #code {
        cancel_error := Pg.cancel_query(c);

        assert(cancel_error.kind != .NONE, "an unanswered cancel request was reported as sent");
    });

    Pg.close(c);
    Pg.free(*config);
    Io.close(listener);
}

// The pool's memory, wiped as it is freed: whoever still reads it sees a pool that is not closed.
watched_pool: *Pg.Pool;
underlying: Allocator;

wipe_pool_on_free :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    if mode == .FREE && old_memory && old_memory == watched_pool {
        memset(old_memory, 0, size_of(Pg.Pool));
        watched_pool = null;
    }

    return underlying.proc(mode, size, old_size, old_memory, underlying.data);
}

// A health check that the borrower ran out of time for gives the connection back to whoever else is waiting.
pings: int;

test_timed_out_health_check_wakes_a_waiter :: () {
    listener, error := Io.tcp_listen("127.0.0.1:0");

    assert(error == .NONE);

    server := Io.spawn((listener: Io.Tcp_Listener) {
        while true {
            tcp, accept_error := Io.accept(listener);

            if accept_error != .NONE return;

            Io.spawn((tcp: Io.Tcp_Stream) {
                greeting := u8.[#char "R", 0, 0, 0, 8, 0, 0, 0, 0, #char "Z", 0, 0, 0, 5, #char "I"];
                ready := u8.[#char "Z", 0, 0, 0, 5, #char "I"];
                buffer: [512] u8;

                Io.read(Io.reader_of(tcp), buffer);
                Io.write(Io.writer_of(tcp), greeting);

                while true {
                    count, read_error := Io.read(Io.reader_of(tcp), buffer);

                    if read_error != .NONE || count == 0 break;

                    // The first Sync is never answered.
                    if buffer[0] != #char "S" continue;

                    pings += 1;

                    if pings > 1 Io.write(Io.writer_of(tcp), ready);
                }

                Io.close(tcp);
            }, tcp);
        }
    }, listener);

    address, _ := Io.local_address(listener);
    config, parse_error := Pg.parse_config(tprint("postgres://u@127.0.0.1:%/d?sslmode=disable", address.port));

    assert(parse_error.kind == .NONE);

    pool, pool_error := Pg.create_pool(config, .{ max_size = 1, health_check_after = 0, acquire_timeout = 10_000 });

    assert(pool_error.kind == .NONE, Pg.error_text(pool_error));

    c, acquire_error := Pg.acquire(pool);

    assert(acquire_error.kind == .NONE, Pg.error_text(acquire_error));
    Pg.release(pool, c);
    Io.sleep(5);

    Waiter :: struct {
        pool: *Pg.Pool;
        done: bool;
    }

    impatient := Waiter.{ pool = pool };
    patient := Waiter.{ pool = pool };

    Io.spawn((waiter: *Waiter) {
        Io.with_deadline(100, #code {
            _, timed_out := Pg.acquire(waiter.pool);

            assert(timed_out.kind == .TIMED_OUT, Pg.error_text(timed_out));
        });
        waiter.done = true;
    }, *impatient);

    Io.sleep(20);

    Io.spawn((waiter: *Waiter) {
        got, waited := Pg.acquire(waiter.pool);

        assert(waited.kind == .NONE, Pg.error_text(waited));
        Pg.release(waiter.pool, got);
        waiter.done = true;
    }, *patient);

    for 1..300 {
        if patient.done break;
        Io.sleep(10);
    }

    assert(impatient.done && patient.done, "the second borrower was not told the connection is free");

    Pg.close(pool);
    Pg.free(*config);
    Io.cancel(server);
    Io.close(listener);
}

// A pool closed while a fiber waits in `acquire` outlives that wait, even when the last borrowed connection is broken.
test_pool_closed_under_a_waiter :: () {
    listener, error := Io.tcp_listen("127.0.0.1:0");

    assert(error == .NONE);

    Io.spawn((listener: Io.Tcp_Listener) {
        greeting := u8.[#char "R", 0, 0, 0, 8, 0, 0, 0, 0, #char "Z", 0, 0, 0, 5, #char "I"];
        buffer: [512] u8;

        tcp, _ := Io.accept(listener);

        Io.read(Io.reader_of(tcp), buffer);
        Io.write(Io.writer_of(tcp), greeting);

        while true {
            count, read_error := Io.read(Io.reader_of(tcp), buffer);
            if read_error != .NONE || count == 0 break;
        }

        Io.close(tcp);
    }, listener);

    address, _ := Io.local_address(listener);
    config, parse_error := Pg.parse_config(tprint("postgres://u@127.0.0.1:%/d?sslmode=disable", address.port));

    assert(parse_error.kind == .NONE);

    underlying = context.allocator;

    pool: *Pg.Pool;
    pool_error: Pg.Pg_Error;

    {
        push_allocator(wipe_pool_on_free, null);

        pool, pool_error = Pg.create_pool(config, .{ max_size = 1 });
    }

    assert(pool_error.kind == .NONE, Pg.error_text(pool_error));

    watched_pool = pool;

    c, acquire_error := Pg.acquire(pool);

    assert(acquire_error.kind == .NONE, Pg.error_text(acquire_error));

    Waiter :: struct {
        pool: *Pg.Pool;
        error: Pg.Pg_Error;
        done: bool;
    }

    waiter := Waiter.{ pool = pool };

    Io.spawn((waiter: *Waiter) {
        // The last fiber out frees the pool, so this one watches too.
        push_allocator(wipe_pool_on_free, null);

        _, waiter.error = Pg.acquire(waiter.pool);
        waiter.done = true;
    }, *waiter);

    Io.sleep(20);

    c.broken = true; // the server went away

    {
        push_allocator(wipe_pool_on_free, null);

        Pg.close(pool);
        Pg.release(pool, c);

        for 1..500 {
            if waiter.done break;
            Io.sleep(2);
        }
    }

    assert(waiter.done && waiter.error.kind == .USAGE, "the waiting acquire: %", Pg.error_text(waiter.error));
    assert(watched_pool == null, "the closed pool was never freed");

    Pg.free(*config);
    Io.close(listener);
}

//= stdout
//| ok
//= stderr
