#import "Basic";
#import "Extensions/WebSocket";
D :: #import "Extensions/Deflate";
#load "../../test-support/counting-allocator.jai";

main :: () {
    tally: Tally;

    {
        push_allocator(tally_proc, *tally);
        packed := D.deflate(cast([] u8) "hello hello hello", .MESSAGE);

        defer free(packed.data);

        for split: 0..packed.count {
            codec: Ws_Codec;
            codec.role = .CLIENT;
            codec.compression.enabled = true;
            defer free(*codec);
            wire: [..] u8;

            defer array_free(wire);
            assert(ws_frame(*wire, .TEXT, .{ split, packed.data }, .{ final = false, compressed = true }).kind == .NONE);
            assert(ws_frame(*wire, .PING, cast([] u8) "control").kind == .NONE);
            assert(ws_frame(*wire, .CONTINUATION, .{ packed.count - split, packed.data + split }).kind == .NONE);
            used, event := parse(*codec, wire);

            assert(event.kind == .PING);
            _, event = parse(*codec, .{ wire.count - used, wire.data + used });
            assert(event.kind == .MESSAGE && cast(string) event.data == "hello hello hello");
            wire.count = 0;
            // The second zlib message refers to the previous message's history.
            assert(ws_frame(*wire, .TEXT, u8.[0xCA, 0x40, 0x17, 0, 0], .{ compressed = true }).kind == .NONE);
            _, event = parse(*codec, wire);
            assert(event.kind == .MESSAGE && cast(string) event.data == "hello hello hello");
        }

        for no_context: 0..1 {
            codec: Ws_Codec;
            codec.role = .CLIENT;
            codec.compression.enabled = true;
            codec.compression.server_no_context_takeover = no_context == 1;
            defer free(*codec);
            wire: [..] u8;

            defer array_free(wire);
            ws_frame(*wire, .TEXT, packed, .{ compressed = true });
            _, event := parse(*codec, wire);

            assert(event.kind == .MESSAGE);
            wire.count = 0;
            ws_frame(*wire, .TEXT, u8.[0xCA, 0x40, 0x17, 0, 0], .{ compressed = true });
            _, event = parse(*codec, wire);
            assert((event.kind == .MESSAGE) == (no_context == 0));
        }

        codec: Ws_Codec;
        codec.role = .CLIENT;
        codec.compression.enabled = true;
        codec.limits.max_message_size = 16;
        defer free(*codec);
        source := NewArray(4096, u8);

        defer free(source.data);
        bomb := D.deflate(source, .MESSAGE);

        defer free(bomb.data);
        wire: [..] u8;

        defer array_free(wire);
        ws_frame(*wire, .BINARY, bomb, .{ compressed = true });
        _, event := parse(*codec, wire);

        assert(event.kind == .ERROR);

        // A negotiated window below 15 still compresses, within that window, for either role.
        for role: Ws_Role.[.CLIENT, .SERVER] for bits : 8..15 {
            settings: Ws_Deflate;
            settings.enabled = true;
            settings.client_max_window_bits = bits;
            settings.server_max_window_bits = bits;

            text := NewArray(4000, u8);

            defer free(text.data);
            for *text it.* = cast,trunc(u8) ((it_index % 100) * 37 + (it_index % 100) / 7);

            sent := ws_deflate(role, settings, text, .[]);

            defer free(sent.data);
            assert(sent.count < text.count / 4, "window bits % stored the message: % of %", bits, sent.count, text.count);
            plain, failure := D.inflate(sent, .MESSAGE, .{ max_output = 4000, window_bits = bits });

            assert(failure.kind == .NONE && cast(string) plain == cast(string) text);
            free(plain.data);
        }

        // Failed inflation and every truncated/corrupted stream release allocations.
        for i: 0..packed.count {
            plain, failure := D.inflate(.{ i, packed.data }, .MESSAGE, .{ max_output = 64 });
            if failure.kind == .NONE free(plain.data);
        }
    }

    assert(tally.outstanding == 0);
}

//= exit 0
