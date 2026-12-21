#import "Extensions/Text";

WS_OPCODES :: u8.[0, 1, 2, 8, 9, 10];

// What a stream of bytes decodes to when the codec is fed `piece` bytes at a time (0: all at once).
ws_summary :: (bytes: [] u8, role: Target.Ws_Role, compressed: bool, piece: int, options: Target.Ws_Limits) -> string {
    codec := Target.Ws_Codec.{ role = role, limits = options };
    codec.compression.enabled = compressed;
    defer Target.free(*codec);

    builder: String_Builder;
    at := 0;

    for 1..20000 {
        count := bytes.count - at;
        if piece > 0 count = min(count, piece);

        used, event := Target.parse(*codec, .{ count, bytes.data + at });

        assert(used >= 0 && used <= count, "parse uses no more than it is given");
        at += used;

        if event.kind == .NEED_MORE {
            assert(used == count, "NEED_MORE means every byte was used");
            if at >= bytes.count break;
            continue;
        }

        print_to_builder(*builder, "%/%/%/", event.kind, event.opcode, event.code);
        append(*builder, string.{ event.data.count, event.data.data });
        append(*builder, "\n");

        if event.kind == .ERROR {
            print_to_builder(*builder, "% % %\n", event.error.kind, event.error.message, event.error.offset);
            break;
        }

        if event.kind == .CLOSE break;
    }

    return builder_to_string(*builder,, temp);
}

// A stream of frames with plausible headers, damaged here and there.
ws_random_stream :: (r: *Rng, role: Target.Ws_Role) -> [..] u8 {
    out: [..] u8;
    out.allocator = temp;

    for 0..below(r, 4) {
        data := gen(r, string);
        if data.count > 140 data.count = 140;

        opcode := cast(Target.Ws_Opcode) WS_OPCODES[below(r, WS_OPCODES.count)];
        key: [4] u8;

        for 0..3 key[it] = gen(r, u8);

        Target.ws_frame(*out, opcode, .{ data.count, data.data }, Target.Ws_Frame_Options.{ final = !chance(r, 3), masked = role == .SERVER, key = key, compressed = chance(r, 8) });
    }

    if chance(r, 2) && out.count > 0 {
        out[below(r, out.count)] ^= gen(r, u8);
        if chance(r, 3) out.count = below(r, out.count + 1);
    }

    return out;
}

// However the bytes are split, the codec reports the same frames and the same failure.
fuzz_websocket_split_agrees :: (r: *Rng) {
    role := cast(Target.Ws_Role) below(r, 2);
    compressed := chance(r, 3);
    bytes: [] u8;

    if chance(r, 3) {
        input := gen(r, string);
        bytes = .{ input.count, input.data };
    } else {
        stream := ws_random_stream(r, role);
        bytes = .{ stream.count, stream.data };
    }

    options := Target.Ws_Limits.{ max_frame_size = ifx chance(r, 4) then 64 else 1 << 20, max_message_size = ifx chance(r, 4) then 100 else 1 << 20 };
    whole := ws_summary(bytes, role, compressed, 0, options);
    pieces := ws_summary(bytes, role, compressed, 1 + below(r, 9), options);

    assert(whole == pieces, "splitting the input does not change what the codec reports");
}

// Messages framed by one side, fragmented, read by the other side: same opcode and payload.
fuzz_websocket_round_trip :: (r: *Rng) {
    sender := cast(Target.Ws_Role) below(r, 2);
    receiver: Target.Ws_Role = ifx sender == .CLIENT then .SERVER else .CLIENT;

    payload: string;
    opcode := ifx chance(r, 2) then Target.Ws_Opcode.TEXT else Target.Ws_Opcode.BINARY;

    if opcode == .TEXT {
        builder: String_Builder;

        for 0..below(r, 30) {
            encoded: [4] u8;
            code := random_code_point(r);

            if code >= 0xD800 && code <= 0xDFFF || code > 0x10FFFF code = 0x41;

            size := encode(code, encoded.data);

            append(*builder, string.{ size, encoded.data });
        }

        payload = builder_to_string(*builder,, temp);
    } else payload = gen(r, string);

    key: [4] u8;
    for 0..3 key[it] = gen(r, u8);

    out: [..] u8;
    out.allocator = temp;

    // One message in fragments, with a ping between two of them.
    at := 0;
    first := true;
    fragments := 0;

    while true {
        // An exhausted input draws 0 for every number, so empty fragments stop after a while.
        fragments += 1;
        count := min(payload.count - at, ifx fragments <= 40 then below(r, 40) else 40);
        last := at + count >= payload.count;
        error := Target.ws_frame(*out, ifx first then opcode else Target.Ws_Opcode.CONTINUATION, .{ count, payload.data + at }, Target.Ws_Frame_Options.{ final = last, masked = sender == .CLIENT, key = key });

        assert(error.kind == .NONE, "a data frame writes");
        at += count;
        first = false;
        if last break;

        if chance(r, 3) assert(Target.ws_frame(*out, .PING, .{ 2, "hi".data }, Target.Ws_Frame_Options.{ masked = sender == .CLIENT, key = key }).kind == .NONE, "a ping writes");
    }

    codec := Target.Ws_Codec.{ role = receiver };

    defer Target.free(*codec);

    view: [] u8 = .{ out.count, out.data };
    got := false;

    for 1..1000 {
        used, event := Target.parse(*codec, view);

        view = .{ view.count - used, view.data + used };

        if event.kind == .PING continue;

        assert(event.kind == .MESSAGE, "the message arrives");
        assert(event.opcode == opcode, "the opcode survives");
        assert(string.{ event.data.count, event.data.data } == payload, "the payload survives");
        got = true;
        break;
    }

    assert(got && view.count == 0, "the whole stream is consumed");
}
