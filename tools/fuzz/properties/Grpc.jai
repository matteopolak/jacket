// Fragmentation preserves arbitrary message bytes without a decoded message queue. Storage grows
// with the bytes received, at most doubling, and never with the declared length.
fuzz_grpc_envelopes :: (r: *Rng) {
    input := gen(r, string);
    framed, error := Target.frame_message(.{ input.count, input.data });

    assert(error == .NONE);
    defer free(framed.data);
    decoder: Target.Envelope_Decoder;
    decoder.max_message = input.count;
    defer Target.free_decoder(*decoder);
    at := 0;
    while at < framed.count {
        count := min(framed.count - at, 1 + cast(int) (gen(r, u8) % 17));
        used, failure := Target.feed_envelope(*decoder, .{ count, framed.data + at });

        assert(failure == .NONE && used == count);
        at += used;
        assert(decoder.payload.allocated <= max(8, 2 * input.count));
    }

    assert(decoder.ready);
    bytes := Target.take_message(*decoder);

    defer if bytes.data free(bytes.data);
    assert(string.{ bytes.count, bytes.data } == input);
    assert(Target.finish_envelopes(*decoder) == .NONE);
}

// Declared-size errors precede allocation; arbitrary incomplete frames stay bounded.
fuzz_grpc_damaged :: (r: *Rng) {
    input := gen(r, string);
    decoder: Target.Envelope_Decoder;
    decoder.max_message = 65536;
    defer Target.free_decoder(*decoder);
    used, failure := Target.feed_envelope(*decoder, .{ input.count, input.data });

    assert(used >= 0 && used <= input.count && decoder.payload.allocated <= 65536);
    if failure == .TOO_LARGE assert(decoder.payload.count == 0);

    if decoder.ready {
        bytes := Target.take_message(*decoder);
        if bytes.data free(bytes.data);
    }
}

// Binary metadata round-trips arbitrary octets and retains repeated names.
fuzz_grpc_metadata :: (r: *Rng) {
    input := gen(r, string);
    fields, valid := Target.encode_metadata(Target.Metadata_Entry.[.{ "data-bin", input }, .{ "data-bin", input }]);

    assert(valid);
    metadata, decoded := Target.decode_metadata(fields);

    defer Target.free_metadata(*metadata);
    assert(decoded && metadata.count == 2);
    assert(metadata[0].value == input && metadata[1].value == input);
}

// Negotiated gzip survives arbitrary fragmentation; corrupt member lengths never
// expose a partial message, and compressed/decompressed storage stays bounded.
fuzz_grpc_gzip :: (r: *Rng) {
    input := gen(r, string);
    framed, error := Target.frame_message(.{ input.count, input.data }, compression = .GZIP);

    assert(error == .NONE);
    defer free(framed.data);
    decoder: Target.Envelope_Decoder;
    decoder.compression = .GZIP;
    decoder.max_message = input.count;
    decoder.max_wire_message = framed.count - 5;
    defer Target.free_decoder(*decoder);
    at := 0;
    while at < framed.count {
        count := min(framed.count - at, 1 + cast(int) (gen(r, u8) % 17));
        used, failure := Target.feed_envelope(*decoder, .{ count, framed.data + at });

        assert(failure == .NONE && used == count);
        at += used;
        assert(decoder.payload.allocated <= max(8, 2 * max(input.count, framed.count - 5)));
    }

    assert(decoder.ready && decoder.compressed);
    bytes := Target.take_message(*decoder);

    defer if bytes.data free(bytes.data);
    assert(string.{ bytes.count, bytes.data } == input);
    framed[framed.count - 1] ^= 0x80;
    broken: Target.Envelope_Decoder;
    broken.compression = .GZIP;
    broken.max_message = input.count;
    broken.max_wire_message = framed.count - 5;
    defer Target.free_decoder(*broken);
    _, failure := Target.feed_envelope(*broken, framed);

    assert(failure == .INVALID_COMPRESSION && !broken.ready);
}

// A message over the receiver's limits is refused whatever the split: a declared length over the
// limit before any payload storage, and a gzip member that inflates past `max_message` (a small
// wire message of repeated bytes) without a ready message. Storage never grows past the limits.
fuzz_grpc_payload_bound :: (r: *Rng) {
    input: string;

    if chance(r, 2) {
        input = gen(r, string);
    } else {
        // Highly compressible: thousands of bytes from a wire message of a few dozen.
        input = alloc_string(below(r, 20000),, temp);
        memset(input.data, cast(u8) gen(r, u8), input.count);
    }

    compression := ifx chance(r, 2) then Target.Compression.GZIP else .IDENTITY;
    framed, error := Target.frame_message(.{ input.count, input.data }, max_message = input.count, compression = compression, max_wire_message = 1 << 30);

    assert(error == .NONE);
    defer free(framed.data);
    wire := framed.count - 5;
    decoder: Target.Envelope_Decoder;
    decoder.compression = .GZIP;
    decoder.max_message = below(r, input.count + 2);
    decoder.max_wire_message = ifx chance(r, 2) then wire else below(r, wire + 2);
    defer Target.free_decoder(*decoder);
    over := input.count > decoder.max_message || wire > decoder.max_wire_message;
    at := 0;
    failure: Target.Wire_Error;

    while at < framed.count && failure == .NONE {
        count := min(framed.count - at, 1 + below(r, 4096));
        used: int;
        used, failure = Target.feed_envelope(*decoder, .{ count, framed.data + at });

        at += used;
        assert(decoder.payload.allocated <= max(8, 2 * max(decoder.max_message, decoder.max_wire_message)), "storage stays within the limits");
        if failure == .TOO_LARGE && (wire > decoder.max_wire_message || compression == .IDENTITY) assert(decoder.payload.allocated == 0, "a declared length over the limit is refused before storage");
    }

    if over {
        assert(failure == .TOO_LARGE && !decoder.ready, "a message over the limits is refused");
    } else {
        assert(failure == .NONE && decoder.ready, "a message within the limits is read");
        bytes := Target.take_message(*decoder);

        defer if bytes.data free(bytes.data);
        assert(string.{ bytes.count, bytes.data } == input, "the message reads back");
    }
}
