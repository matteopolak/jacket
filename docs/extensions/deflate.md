# Deflate

`Extensions/Deflate` compresses and decompresses DEFLATE (RFC 1951) with zlib and gzip framing. It's written in Jai with no foreign library, so it runs everywhere, wasm and the playground included, and [`Image`](image.md) uses it for PNG.

```jai
#import "Basic";
#import "Extensions/Deflate";

main :: () {
    text := "hello hello hello hello hello hello";
    packed := deflate(cast([] u8) text, .GZIP, .{ level = 9 });
    defer free(packed.data);

    plain, error := inflate(packed, .GZIP);
    defer free(plain.data);
    print("% -> % bytes, %\n", text.count, packed.count, cast(string) plain);

    packed[packed.count - 1] += 1;
    _, error = inflate(packed, .GZIP);
    print("%\n", error.kind);
}
```

```text
35 -> 28 bytes, hello hello hello hello hello hello
CHECKSUM
```

`level` runs from 0 (stored) to 9, with 6 the default. Results come from `context.allocator` and belong to you. `inflate` stops at `max_output`, 1 GiB by default, and `inflate_into(packed, buffer)` writes into your buffer without allocating. A `Deflate_Error` has a `kind` (`.NONE` on success, otherwise `.CORRUPT`, `.TRUNCATED`, `.CHECKSUM`, `.TOO_LARGE`, `.TRAILING_DATA`, `.UNSUPPORTED` or `.INVALID_OPTIONS`) and a literal `message` such as `bad zlib header`, owns nothing, and `error_text` renders it. `crc32(bytes)` is here too, where `crc32(more, crc)` continues a value.

## Framing

| Framing | What it is |
| --- | --- |
| `.RAW` | bare blocks |
| `.ZLIB` | a header and Adler-32, as in PNG's IDAT |
| `.GZIP` | a member with a CRC-32 and size trailer |
| `.MESSAGE` | a sync-flushed protocol message, [below](#sync-flushed-protocol-messages) |

`inflate` requires the whole input to be one valid stream and checks every checksum before returning any output. Concatenated gzip members are decoded under one `max_output`, and a bad later member discards the whole result, which suits bounded protocol payloads. `.{ ignore_trailing = true }` stops after the first stream. Zlib preset dictionaries aren't supported.

## Sync-flushed protocol messages

`.MESSAGE` is raw blocks ending at a sync-flush boundary with the final four bytes left off, the form [WebSocket permessage-deflate](websocket.md) uses. `deflate` writes it and `inflate` restores the boundary and requires the message to end there. It's the only framing that takes `dictionary` and `window_bits`:

```jai fragment
packed := deflate(data, .MESSAGE, .{ dictionary = history, window_bits = 15 });
plain, error := inflate(packed, .MESSAGE, .{ dictionary = history, max_output = 1024 });
```

The dictionary is borrowed: the encoder uses its last 32 KiB and the decoder requires it to fit the window, and the output budget doesn't count it. Matches beyond the negotiated window of 8 to 15 bits are rejected. To keep context between messages, keep only the tail of earlier decompressed ones, and pass an empty dictionary to reset. A failure returns nothing allocated. This is a decoder for whole messages, not for arbitrary chunks of a stream.
