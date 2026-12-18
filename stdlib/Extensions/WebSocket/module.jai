// WebSocket (RFC 6455) framing and messages with bounded permessage-deflate (RFC 7692), plus a
// connection type for servers (`ws_upgrade`) and clients (`ws_connect`). The codec is sans-IO: feed
// it bytes with [parse] and build frames with [ws_frame]. Event bytes belong to the codec until
// the next parse; release it with [free].
//
// ```jai
// #import "Extensions/WebSocket";
//
// frame: [..] u8;
// defer array_free(frame);
// assert(ws_frame(*frame, .TEXT, cast([] u8) "hi").kind == .NONE);
//
// codec := Ws_Codec.{ role = .CLIENT };
// defer free(*codec);
// used, event := parse(*codec, frame);
// assert(used == frame.count && event.kind == .MESSAGE);
// assert(event.data.count == 2);
// ```

// Which end a [Ws_Codec] is parsing for. A `.SERVER` codec reads frames from a client, which must
// be masked; a `.CLIENT` codec reads unmasked frames from a server.
Ws_Role :: enum {
    SERVER;
    CLIENT;
}

// The kind of a frame, with the protocol's numeric values. Control frames (`CLOSE`, `PING`,
// `PONG`) are 8 and above.
Ws_Opcode :: enum u8 {
    CONTINUATION :: 0;
    TEXT :: 1;
    BINARY :: 2;
    CLOSE :: 8;
    PING :: 9;
    PONG :: 10;
}

// Why a WebSocket operation failed.
Ws_Error_Kind :: enum {
    NONE;
    PROTOCOL; // the peer broke the framing rules
    UTF8; // a text message or close reason is not valid UTF-8
    LIMIT; // a frame or message exceeds [Ws_Limits]
    COMPRESSION; // a compressed message did not inflate
    HANDSHAKE; // the upgrade request, response or extension offer was invalid
    TRANSPORT; // the underlying connection failed
    TIMED_OUT; // a [Ws_Options] timeout elapsed
    CLOSED; // the connection is closing or already disposed
}

// The outcome of a WebSocket operation; `kind` is `.NONE` on success. `message` is static, `offset`
// is a byte position in the stream when known.
Ws_Error :: struct {
    kind: Ws_Error_Kind;
    message: string;
    offset: s64;
}

// A one-line description of an error, for logs.
//
// ```jai
// assert(error_text(Ws_Error.{}) == "no error");
// assert(error_text(Ws_Error.{ .LIMIT, "frame exceeds limit", 12 }) == "LIMIT at byte 12: frame exceeds limit");
// ```
error_text :: (error: Ws_Error) -> string {
    if error.kind == .NONE return "no error";

    return tprint("% at byte %: %", error.kind, error.offset, error.message);
}

// Size limits for incoming data and for [ws_frame]. Exceeding one fails with `.LIMIT`.
Ws_Limits :: struct {
    max_frame_size: s64 = 16 << 20;
    max_message_size: s64 = 64 << 20; // after decompression
}

// The negotiated permessage-deflate settings. Parse an offer or response with [ws_negotiate]; the
// `*_present` flags record which window parameters were stated explicitly.
Ws_Deflate :: struct {
    enabled: bool;
    server_window_present: bool;
    client_window_present: bool;
    server_no_context_takeover: bool;
    client_no_context_takeover: bool;
    server_max_window_bits: int = 15;
    client_max_window_bits: int = 15;
}

// What [parse] and [read] found.
Ws_Event_Kind :: enum {
    NEED_MORE; // the input ended mid-frame; feed more bytes
    MESSAGE; // a complete text or binary message
    PING;
    PONG;
    CLOSE;
    ERROR; // see `error`; the codec stays failed
}

// One event. `data` is a borrowed view of the message or control payload, valid until the next
// parse. `opcode` tells text from binary; `code` is the status of a close frame.
Ws_Event :: struct {
    kind: Ws_Event_Kind;
    opcode: Ws_Opcode;
    data: [] u8;
    code: u16;
    error: Ws_Error;
}

// How [ws_frame] writes a frame. `.{}` is a final, unmasked, uncompressed frame, which is what a
// server sends.
//
// ```jai
// out: [..] u8;
// defer array_free(out);
// options := Ws_Frame_Options.{ masked = true, key = .[1, 2, 3, 4] }; // a client's frame
// assert(ws_frame(*out, .TEXT, cast([] u8) "hi", options).kind == .NONE);
// assert(out.count == 8 && out[1] == 0x82);
// ```
Ws_Frame_Options :: struct {
    final := true; // false: a fragment, to be followed by `.CONTINUATION` frames
    compressed: bool; // the data is a permessage-deflate message (see [ws_deflate])
    masked: bool; // XOR the data with `key`, as every frame a client sends must be
    key: [4] u8;
    limits: Ws_Limits;
}

// An incremental frame parser for one direction of a connection. Set `role`, `limits` and
// `compression` before the first [parse]; the other fields are its state. Release it with
// [free].
Ws_Codec :: struct {
    role: Ws_Role;
    limits: Ws_Limits;
    compression: Ws_Deflate;
    state: Codec_State; // the parser's position; leave it alone
}

// Parses frames from `bytes` until one message or control frame is complete, and returns how many
// bytes it used and the event. Feed the rest of `bytes` (from `used` on) to the next call.
// `.NEED_MORE` means every byte was used and the frame is not complete. An `.ERROR` is final:
// every later call returns it again. `event.data` is valid until the next call.
//
// ```jai
// frame: [..] u8;
// defer array_free(frame);
// ws_frame(*frame, .PING, cast([] u8) "p");
// codec := Ws_Codec.{ role = .CLIENT };
// defer free(*codec);
// used, event := parse(*codec, array_view(frame, 0, 1));
// assert(used == 1 && event.kind == .NEED_MORE);
// used, event = parse(*codec, array_view(frame, 1));
// assert(event.kind == .PING && cast(string) event.data == "p");
// ```
parse :: (c: *Ws_Codec, bytes: [] u8) -> used: s64, event: Ws_Event {
    if c.state.error.kind != .NONE return 0, .{ kind = .ERROR, error = c.state.error };
    if c.state.closed return 0, .{ kind = .CLOSE };

    if c.state.delivered {
        c.state.message.count = 0;
        c.state.delivered = false;
    }

    while used < bytes.count {
        if c.state.header_count < c.state.header_size {
            c.state.header[c.state.header_count] = bytes[used];
            c.state.header_count += 1;
            used += 1;
            c.state.offset += 1;
            if c.state.header_count == 2 {
                tag := c.state.header[1] & 127;

                c.state.header_size = 2 + (ifx tag == 126 then 2 else ifx tag == 127 then 8 else 0) + (ifx c.state.header[1] & 128 then 4 else 0);
                // Reject invalid short headers before waiting for extended lengths or keys.
                c.state.error = check_header(c);
                if c.state.error.kind != .NONE return used, .{ kind = .ERROR, error = c.state.error };
            }

            if c.state.header_count < c.state.header_size continue;

            c.state.error = begin_frame(c);
            if c.state.error.kind != .NONE return used, .{ kind = .ERROR, error = c.state.error };
        }

        control := cast(u8) c.state.opcode >= 8;
        into := *c.state.message;

        if control into = *c.state.control;

        count := min(bytes.count - used, c.state.length - c.state.received);
        start := into.count;

        array_reserve(into, start + count);

        for i: 0..count - 1 {
            byte := bytes[used + i];
            if c.state.masked byte ^= c.state.header[c.state.header_size - 4 + ((c.state.received + i) & 3)];

            into.data[start + i] = byte;

            if !control && !c.state.compressed && c.state.message_opcode == .TEXT && !utf_byte(c, byte) {
                c.state.error = .{ .UTF8, "invalid text UTF-8", c.state.offset + i };
                return used + i + 1, .{ kind = .ERROR, error = c.state.error };
            }
        }

        into.count += count;
        used += count;
        c.state.offset += count;
        c.state.received += count;
        if c.state.received != c.state.length continue;

        c.state.header_count = 0;
        c.state.header_size = 2;

        if control {
            event.opcode = c.state.opcode;
            event.data = c.state.control;
            if c.state.opcode == .PING event.kind = .PING;
            else if c.state.opcode == .PONG event.kind = .PONG;
            else {
                event.kind = .CLOSE;
                c.state.error = check_close(c.state.control, c.state.offset - c.state.length);
                if c.state.error.kind != .NONE return used, .{ kind = .ERROR, error = c.state.error };

                c.state.closed = true;
                if c.state.control.count >= 2 event.code = ((cast(u16) c.state.control[0]) << 8) | cast(u16) c.state.control[1];
            }

            return used, event;
        }

        if !c.state.final continue;

        c.state.fragmented = false;
        if c.state.compressed {
            window_bits := ifx c.role == .SERVER then c.compression.client_max_window_bits else c.compression.server_max_window_bits;
            output, failure := Deflate.inflate(c.state.message, .MESSAGE, .{ dictionary = c.state.dictionary, max_output = c.limits.max_message_size, window_bits = window_bits });

            if failure.kind != .NONE {
                c.state.error = .{ .COMPRESSION, failure.message, c.state.offset - c.state.length };
                return used, .{ kind = .ERROR, error = c.state.error };
            }

            c.state.message.count = 0;
            append_data(*c.state.message, output);
            free(output.data);

            if c.state.message_opcode == .TEXT {
                for c.state.message if !utf_byte(c, it) {
                    c.state.error = .{ .UTF8, "invalid decompressed text UTF-8", c.state.offset };
                    return used, .{ kind = .ERROR, error = c.state.error };
                }
            }

            no_context := ifx c.role == .SERVER then c.compression.client_no_context_takeover else c.compression.server_no_context_takeover;
            if !no_context {
                bits := ifx c.role == .SERVER then c.compression.client_max_window_bits else c.compression.server_max_window_bits;
                retain_history(*c.state.dictionary, c.state.message, bits);
            }
        }

        if c.state.utf_remaining != 0 {
            c.state.error = .{ .UTF8, "incomplete text UTF-8", c.state.offset };
            return used, .{ kind = .ERROR, error = c.state.error };
        }

        c.state.delivered = true;

        return used, .{ kind = .MESSAGE, opcode = c.state.message_opcode, data = c.state.message };
    }

    return used, .{};
}

// Appends one frame to `out`. A client must mask every frame with a fresh unpredictable key (see
// [Ws_Frame_Options]). Fails with `.PROTOCOL` for a reserved opcode, a control frame that is
// fragmented, compressed or over 125 bytes, or an invalid close payload, and with `.LIMIT` past
// `options.limits.max_frame_size`; nothing is appended then.
//
// ```jai
// out: [..] u8;
// defer array_free(out);
// assert(ws_frame(*out, .TEXT, cast([] u8) "hi").kind == .NONE);
// assert(out.count == 4 && out[0] == 0x81 && out[1] == 2);
// assert(ws_frame(*out, .PING, .[], .{ final = false }).kind == .PROTOCOL);
// ```
ws_frame :: (out: *[..] u8, opcode: Ws_Opcode, data: [] u8, options := Ws_Frame_Options.{}) -> Ws_Error {
    final := options.final;
    masked := options.masked;
    key := options.key;
    compressed := options.compressed;
    limits := options.limits;

    op := cast(u8) opcode;

    if op != 0 && op != 1 && op != 2 && op != 8 && op != 9 && op != 10 return .{ .PROTOCOL, "reserved opcode", 0 };
    if data.count > limits.max_frame_size || limits.max_frame_size < 0 return .{ .LIMIT, "frame exceeds limit", 0 };
    if op >= 8 && (!final || data.count > 125 || compressed) return .{ .PROTOCOL, "invalid control frame", 0 };
    if compressed && op != 1 && op != 2 return .{ .PROTOCOL, "invalid compression bit", 0 };

    if opcode == .CLOSE {
        error := check_close(data, 0);
        if error.kind != .NONE return error;
    }

    array_add(out, op | (ifx final then cast(u8) 128 else 0) | (ifx compressed then cast(u8) 64 else 0));
    mask: u8 = ifx masked then 128 else 0;
    if data.count < 126 array_add(out, mask | cast(u8) data.count);
    else {
        array_add(out, mask | (ifx data.count <= 65535 then cast(u8) 126 else 127));
        width := ifx data.count <= 65535 then 2 else 8;
        for < i: 0..width - 1 array_add(out, cast,trunc(u8) (cast(u64) data.count >> (i * 8)));
    }

    if masked for key array_add(out, it);

    start := out.count;

    append_data(out, data);
    if masked for i: 0..data.count - 1 out.data[start + i] ^= key[i & 3];

    return .{};
}

// Compresses one message for sending as `role`, with the window that role negotiated (`client_max_window_bits` for a
// client, `server_max_window_bits` for a server). `history` is the sender's retained context, empty without it. The result is
// a sync-flushed raw deflate message that must be freed. Send it with `compressed = true` in
// [ws_frame].
//
// ```jai
// packed := ws_deflate(.CLIENT, .{ enabled = true }, cast([] u8) "hello hello hello", .[]);
// defer free(packed.data);
// assert(packed.count > 0);
// ```
ws_deflate :: (role: Ws_Role, settings: Ws_Deflate, data: [] u8, history: [] u8) -> [] u8 {
    bits := ifx role == .CLIENT then settings.client_max_window_bits else settings.server_max_window_bits;

    return Deflate.deflate(data, .MESSAGE, .{ dictionary = history, window_bits = bits });
}

// Releases the codec's buffers and resets every field, `role` and `limits` included, so the
// codec must be set up again before reuse. Event data from it is invalid afterwards.
//
// ```jai
// codec := Ws_Codec.{ role = .CLIENT };
// free(*codec);
// assert(codec.role == .SERVER);
// ```
free :: (c: *Ws_Codec) {
    array_free(c.state.message);
    array_free(c.state.control);
    array_free(c.state.dictionary);
    c.* = .{};
}

#scope_module

Codec_State :: struct {
    header: [14] u8;
    header_count: int;
    header_size: int = 2;
    length: s64;
    received: s64;
    offset: s64;
    opcode: Ws_Opcode;
    message_opcode: Ws_Opcode;
    final: bool;
    masked: bool;
    compressed: bool;
    fragmented: bool;
    delivered: bool;
    closed: bool;
    utf_remaining: int;
    utf_low: u8 = 0x80;
    utf_high: u8 = 0xBF;
    message: [..] u8;
    control: [..] u8;
    dictionary: [..] u8;
    error: Ws_Error;
}

#import "Basic";
Deflate :: #import "Extensions/Deflate";

append_data :: (out: *[..] u8, data: [] u8) {
    if data.count == 0 return;
    array_reserve(out, out.count + data.count);
    memcpy(out.data + out.count, data.data, data.count);
    out.count += data.count;
}

check_header :: (c: *Ws_Codec) -> Ws_Error {
    first := c.state.header[0];
    op := first & 15;

    if first & 48 || (op != 0 && op != 1 && op != 2 && op != 8 && op != 9 && op != 10) return .{ .PROTOCOL, "reserved bits or opcode", c.state.offset - 2 };
    if (c.state.header[1] & 128 != 0) != (c.role == .SERVER) return .{ .PROTOCOL, "incorrect masking for role", c.state.offset - 1 };
    if op >= 8 && (!(first & 128) || (c.state.header[1] & 127) > 125 || first & 64) return .{ .PROTOCOL, "invalid control frame", c.state.offset - 2 };
    if first & 64 && (!c.compression.enabled || op == 0) return .{ .PROTOCOL, "unexpected compression bit", c.state.offset - 2 };
    if op < 8 && ((op == 0) != c.state.fragmented) return .{ .PROTOCOL, "invalid continuation sequence", c.state.offset - 2 };

    return .{};
}

begin_frame :: (c: *Ws_Codec) -> Ws_Error {
    tag := c.state.header[1] & 127;
    size: u64 = tag;

    if tag >= 126 {
        size = 0;
        width := ifx tag == 126 then 2 else 8;
        for i: 0..width - 1 size = (size << 8) | cast(u64) c.state.header[2 + i];
        if (tag == 126 && size < 126) || (tag == 127 && (size < 65536 || c.state.header[2] & 128)) return .{ .PROTOCOL, "noncanonical frame length", c.state.offset - c.state.header_size };
    }

    if c.limits.max_frame_size < 0 || size > cast(u64) c.limits.max_frame_size return .{ .LIMIT, "frame exceeds limit", c.state.offset - c.state.header_size };

    c.state.opcode = cast(Ws_Opcode) (c.state.header[0] & 15);
    c.state.final = (c.state.header[0] & 128) != 0;
    c.state.masked = (c.state.header[1] & 128) != 0;
    c.state.length = cast(s64) size;
    c.state.received = 0;
    if cast(u8) c.state.opcode >= 8 {
        c.state.control.count = 0;
        return .{};
    }

    if c.limits.max_message_size < 0 || c.state.length > c.limits.max_message_size - c.state.message.count return .{ .LIMIT, "message exceeds limit", c.state.offset - c.state.header_size };

    if c.state.opcode != .CONTINUATION {
        c.state.message_opcode = c.state.opcode;
        c.state.compressed = (c.state.header[0] & 64) != 0;
        c.state.utf_remaining = 0;
    }

    c.state.fragmented = !c.state.final;

    return .{};
}

utf_byte :: (c: *Ws_Codec, byte: u8) -> bool {
    if c.state.utf_remaining > 0 {
        if byte < c.state.utf_low || byte > c.state.utf_high return false;

        c.state.utf_remaining -= 1;
        c.state.utf_low = 0x80;
        c.state.utf_high = 0xBF;

        return true;
    }

    c.state.utf_low = 0x80;
    c.state.utf_high = 0xBF;
    if byte < 0x80 return true;

    if byte >= 0xC2 && byte <= 0xDF c.state.utf_remaining = 1;
    else if byte >= 0xE0 && byte <= 0xEF {
        c.state.utf_remaining = 2;
        if byte == 0xE0 c.state.utf_low = 0xA0;
        if byte == 0xED c.state.utf_high = 0x9F;
    } else if byte >= 0xF0 && byte <= 0xF4 {
        c.state.utf_remaining = 3;
        if byte == 0xF0 c.state.utf_low = 0x90;
        if byte == 0xF4 c.state.utf_high = 0x8F;
    } else return false;

    return true;
}

check_close :: (data: [] u8, offset: s64) -> Ws_Error {
    if data.count == 1 return .{ .PROTOCOL, "truncated close code", offset };
    if data.count == 0 return .{};

    code := ((cast(u16) data[0]) << 8) | cast(u16) data[1];
    if code < 1000 || code >= 5000 || (code >= 1016 && code < 3000) || code == 1004 || code == 1005 || code == 1006 || code == 1015 return .{ .PROTOCOL, "invalid close code", offset };

    c: Ws_Codec;
    for i: 2..data.count - 1 if !utf_byte(*c, data[i]) return .{ .UTF8, "invalid close reason", offset + i };
    if c.state.utf_remaining != 0 return .{ .UTF8, "incomplete close reason", offset + data.count };

    return .{};
}

#load "handshake.jai";

#if OS == .WASM {
    #load "wasm.jai";
} else {
    #load "connection.jai";
}

#scope_module

retain_history :: (history: *[..] u8, message: [] u8, bits: int) {
    window := (cast(s64) 1) << clamp(bits, 8, 15);
    keep := min(message.count, window);
    old := min(history.count, window - keep);

    for i: 0..old - 1 history.data[i] = history.data[i + history.count - old];

    history.count = old;
    append_data(history, .{ keep, message.data + message.count - keep });
}
