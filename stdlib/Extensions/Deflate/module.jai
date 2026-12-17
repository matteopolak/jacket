// DEFLATE compression (RFC 1951) with its zlib (RFC 1950) and gzip (RFC 1952) wrappers.
// [deflate] compresses, [inflate] decompresses, and [crc32] and [adler32] are the checksums.
//
// ```jai
// #import "Extensions/Deflate";
//
// bytes := cast([] u8) "hello hello hello hello";
// packed := deflate(bytes, .GZIP);
// defer free(packed.data);
//
// unpacked, error := inflate(packed, .GZIP);
// defer free(unpacked.data);
// assert(error.kind == .NONE && cast(string) unpacked == "hello hello hello hello");
// ```
//
// Results are allocated with `context.allocator` and owned by the caller. An error owns nothing:
// its message is a literal.

// The framing around the compressed blocks.
Deflate_Container :: enum u8 {
    RAW; // bare DEFLATE blocks
    ZLIB; // 2-byte header, Adler-32 trailer (PNG's IDAT stream)
    GZIP; // gzip member: header, CRC-32 and size trailer
    MESSAGE; // permessage-deflate (RFC 7692): raw blocks ending at a sync flush, the 00 00 FF FF tail omitted
}

// What went wrong. `.NONE` is success.
Deflate_Error_Kind :: enum u8 {
    NONE;
    CORRUPT; // the data is not a valid stream
    TRUNCATED; // the data ends before the stream does
    CHECKSUM; // the stream decoded but its checksum or size does not match
    TOO_LARGE; // the output would pass `max_output`, or does not fit the buffer
    TRAILING_DATA; // bytes follow the stream and `ignore_trailing` is not set
    UNSUPPORTED; // a valid header the decoder does not handle, such as a zlib preset dictionary
    INVALID_OPTIONS; // the options do not fit the container, or a limit is negative
}

// The outcome of a decode. `message` is a literal; the value owns nothing.
Deflate_Error :: struct {
    kind: Deflate_Error_Kind;
    message: string;
}

// One line describing `error`.
//
// ```jai
// #import "Extensions/Deflate";
//
// _, error := inflate(cast([] u8) "not deflate data");
// assert(error.kind != .NONE && error_text(error).count > 0);
// ```
error_text :: (error: Deflate_Error) -> string {
    if error.kind == .NONE return "no error";

    return tprint("deflate: %", error.message);
}

// Limits and framing rules for [inflate] and [inflate_into]. `.{}` accepts one whole stream of at
// most 1 GiB.
Inflate_Options :: struct {
    // Bounds the result, so a compressed bomb fails with `.TOO_LARGE` instead of exhausting memory.
    max_output: s64 = 1 << 30;

    // Stops after the first stream and ignores the bytes after it. Without it the input must be
    // one stream, or several gzip members that [inflate] concatenates; anything else is
    // `.TRAILING_DATA`.
    ignore_trailing := false;

    // `.MESSAGE` only: the history tail the peer's last message left (at most `1 << window_bits`
    // bytes), borrowed for the call. The output excludes it.
    dictionary: [] u8;

    // `.MESSAGE` only: the history window the peer negotiated, 8 to 15.
    window_bits: int = 15;
}

// Settings for [deflate]. `.{}` is level 6.
Deflate_Options :: struct {
    // 0 stores blocks only, 9 compresses the most; out-of-range values are clamped.
    level: s32 = 6;

    // `.MESSAGE` only: history to seed the compressor with, borrowed for the call. Only its last
    // `1 << window_bits` bytes are used.
    dictionary: [] u8;

    // `.MESSAGE` only: no match reaches farther back than `1 << window_bits` bytes, 8 to 15 (clamped).
    window_bits: int = 15;
}

// Decompresses `data` into a new buffer the caller frees. By default the whole input must be one
// stream (several gzip members are concatenated), and every checksum passes before any output is
// returned. On failure the output is empty and `error.kind` says why.
//
// ```jai
// #import "Extensions/Deflate";
//
// packed := deflate(cast([] u8) "abcabcabc", .ZLIB);
// defer free(packed.data);
//
// output, error := inflate(packed, .ZLIB);
// defer free(output.data);
// assert(error.kind == .NONE);
// assert(cast(string) output == "abcabcabc");
//
// _, error = inflate(cast([] u8) "not deflate data", .ZLIB);
// assert(error.kind != .NONE);
// ```
inflate :: (data: [] u8, container := Deflate_Container.ZLIB, options := Inflate_Options.{}) -> [] u8, Deflate_Error {
    if container == .MESSAGE return inflate_message(data, options);

    failure := check_options(container, options.dictionary, options.window_bits);
    if failure.kind != .NONE return .[], failure;
    if options.max_output < 0 return .[], .{ .INVALID_OPTIONS, "negative output limit" };

    if options.ignore_trailing {
        output, message, _ := inflate_member(data, container, options.max_output);
        return output, error_from(message);
    }

    result: [..] u8;
    at: s64;

    for 1..data.count + 1 {
        remaining: [] u8 = .{ data.count - at, data.data + at };
        member, message, consumed := inflate_member(remaining, container, options.max_output - result.count);

        if message.count || consumed <= 0 || consumed > remaining.count {
            array_reset(*result);
            if member.data free(member.data);
            return .[], error_from(ifx message.count then message else "invalid container length");
        }

        array_add(*result, ..member);
        free(member.data);
        at += consumed;
        if at == data.count return .{ result.count, result.data }, .{};

        if container != .GZIP {
            array_reset(*result);
            return .[], error_from(TRAILING);
        }
    }

    // Every member consumes at least one byte, so the loop above always returns.
    array_reset(*result);

    return .[], error_from(TRAILING);
}

// Like [inflate], into a buffer the caller sized, with no allocation. A stream that expands past
// `output` fails with `.TOO_LARGE` and nothing is written beyond it. A GZIP stream is one member.
// Returns the bytes written; `options.max_output` does not apply and `.MESSAGE` is not accepted.
//
// ```jai
// #import "Extensions/Deflate";
//
// packed := deflate(cast([] u8) "abcabcabc");
// defer free(packed.data);
//
// buffer: [16] u8;
// written, error := inflate_into(packed, buffer);
// assert(error.kind == .NONE && written == 9);
// ```
inflate_into :: (data: [] u8, output: [] u8, container := Deflate_Container.ZLIB, options := Inflate_Options.{}) -> written: s64, Deflate_Error {
    if container == .MESSAGE return 0, .{ .INVALID_OPTIONS, "inflate_into does not take .MESSAGE" };

    failure := check_options(container, options.dictionary, options.window_bits);
    if failure.kind != .NONE return 0, failure;

    s := New(Inflater);

    defer free(s);

    s.out = output.data;
    s.cap = output.count;

    message := inflate_container(s, data, container);
    if message.count return 0, error_from(message);
    if !options.ignore_trailing && s.consumed != data.count return 0, error_from(TRAILING);

    return s.o, .{};
}

// Compresses `data`; the caller frees the result.
//
// ```jai
// #import "Extensions/Deflate";
//
// text := cast([] u8) "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
// packed := deflate(text, .GZIP, .{ level = 9 });
// defer free(packed.data);
// assert(packed.count < text.count);
//
// // A permessage-deflate message, with the previous message as history.
// message := deflate(cast([] u8) "hello hello", .MESSAGE, .{ dictionary = text });
// defer free(message.data);
// ```
deflate :: (data: [] u8, container := Deflate_Container.ZLIB, options := Deflate_Options.{}) -> [] u8 {
    if container == .MESSAGE return compress(data, .RAW, options.level, true, options.dictionary, options.window_bits);

    assert(options.dictionary.count == 0 && options.window_bits == 15, "deflate: dictionary and window_bits apply to .MESSAGE only");

    return compress(data, container, options.level);
}

// CRC-32 (the checksum of gzip and PNG). To continue over more data, pass the previous result.
//
// ```jai
// #import "Extensions/Deflate";
//
// assert(crc32(cast([] u8) "123456789") == 0xCBF43926);
// ```
crc32 :: (data: [] u8, crc: u32 = 0) -> u32 {
    return cast,trunc(u32) Digest.checksum(.CRC32, data, crc);
}

// Adler-32 (the checksum of zlib). To continue over more data, pass the previous result.
//
// ```jai
// #import "Extensions/Deflate";
//
// assert(adler32(cast([] u8) "123456789") == 0x091E01DE);
// ```
adler32 :: (data: [] u8, adler: u32 = 1) -> u32 {
    return cast,trunc(u32) Digest.checksum(.ADLER32, data, adler);
}

#load "tables.jai";
#load "endian.jai";
#load "huffman.jai";
#load "inflate.jai";
#load "stream.jai";
#load "deflate.jai";

#scope_module

#import "Basic";
Digest :: #import "Extensions/Digest";

#scope_file

// A gzip member is at least this long: 10 bytes of header and 8 of trailer.
GZIP_MIN_SIZE :: 18;

// DEFLATE cannot expand a byte past 1032 bytes of output.
MAX_RATIO :: 1032;

error_from :: (message: string) -> Deflate_Error {
    if !message.count return .{};

    return .{ classify(message), message };
}

check_options :: (container: Deflate_Container, dictionary: [] u8, window_bits: int) -> Deflate_Error {
    if container == .MESSAGE {
        if window_bits < 8 || window_bits > 15 return .{ .INVALID_OPTIONS, "invalid window bits" };
        if dictionary.count > (1 << window_bits) return .{ .INVALID_OPTIONS, "dictionary is longer than the window" };

        return .{};
    }

    if dictionary.count || window_bits != 15 return .{ .INVALID_OPTIONS, "dictionary and window_bits apply to .MESSAGE only" };

    return .{};
}

// Decodes a sync-flushed message: restores the tail the sender omitted, with the dictionary as
// history, and requires the message to end there.
inflate_message :: (data: [] u8, options: Inflate_Options) -> [] u8, Deflate_Error {
    failure := check_options(.MESSAGE, options.dictionary, options.window_bits);
    if failure.kind != .NONE return .[], failure;

    dictionary := options.dictionary;
    max_output := options.max_output;

    if max_output < 0 || max_output > 0x7FFFFFFFFFFFFFFF - 32768 return .[], .{ .INVALID_OPTIONS, "invalid output limit" };

    input: [..] u8;

    defer array_free(input);
    array_reserve(*input, data.count + 9);
    if data.count memcpy(input.data, data.data, data.count);

    input.count = data.count;
    for u8.[0, 0, 255, 255, 1, 0, 0, 255, 255] array_add(*input, it);

    s := New(Inflater);

    defer free(s);
    s.growable = true;
    s.max_output = max_output + dictionary.count;
    s.window_limit = 1 << options.window_bits;
    s.cap = min(s.max_output, max(4096, dictionary.count));
    s.out = alloc(max(1, s.cap));
    if dictionary.count memcpy(s.out, dictionary.data, dictionary.count);

    s.o = dictionary.count;
    message := inflate_container(s, input, .RAW);
    if message.count || s.consumed != input.count {
        free(s.out);
        return .[], error_from(ifx message.count then message else "premature final DEFLATE block");
    }

    count := s.o - dictionary.count;
    for i: 0..count - 1 s.out[i] = s.out[i + dictionary.count];

    return .{ count, s.out }, .{};
}

inflate_member :: (data: [] u8, container: Deflate_Container, max_output: s64) -> output: [] u8, message: string, consumed: s64 {
    s := New(Inflater);

    defer free(s);

    s.growable = true;
    s.max_output = max_output;

    hint := data.count * 4;

    // A gzip trailer states the size; believe it when a stream this small could produce it.
    if container == .GZIP && data.count >= GZIP_MIN_SIZE {
        size := cast(s64) le32(data.data + data.count - 4);
        if size <= data.count * MAX_RATIO hint = size;
    }

    hint = max(min(max(hint, 4096), max_output), 0);

    s.cap = hint;
    s.out = alloc(max(hint, 1));

    message := inflate_container(s, data, container);

    if message.count {
        free(s.out);
        return .[], message, 0;
    }

    result: [] u8;
    result.data = s.out;
    result.count = s.o;

    return result, "", s.consumed;
}
