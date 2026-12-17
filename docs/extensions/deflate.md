# Deflate

`Extensions/Deflate` compresses and decompresses DEFLATE (RFC 1951) with zlib and gzip framing, and computes CRC-32 and Adler-32. It is plain Jai with no `#foreign`, so it runs natively, under `jaic -interp`, in `-os wasm` and in the playground. `Extensions/Image` uses it for PNG.

| On text | Deflate | stb |
| --- | --- | --- |
| Inflate speed | about 2.5 times stb's | |
| Level 6 output size | 0.20 of the input | 0.30 of the input |

```jai
#import "Extensions/Deflate";

packed := deflate(bytes, .ZLIB, .{ level = 9 });          // level 0 (stored) to 9, default 6
unpacked, error := inflate(packed, .ZLIB);                // max_output defaults to 1 GiB
written, error2 := inflate_into(packed, buffer);          // no allocation
crc := crc32(bytes);                                      // crc32(more, crc) continues
```

Results use `context.allocator` and belong to the caller. A `Deflate_Error` has a `kind` (`.NONE` on success, else `.CORRUPT`, `.TRUNCATED`, `.CHECKSUM`, `.TOO_LARGE`, `.TRAILING_DATA`, `.UNSUPPORTED` or `.INVALID_OPTIONS`) and a literal `message` such as `bad zlib header`; `error_text(error)` renders it. An error owns nothing.

## Framing

| Framing | What it is |
| --- | --- |
| `.RAW` | Bare blocks |
| `.ZLIB` | A header and Adler-32. PNG's IDAT uses it |
| `.GZIP` | One member with a CRC-32 and size trailer |
| `.MESSAGE` | A sync-flushed protocol message, described [below](#sync-flushed-protocol-messages) |

`inflate` requires the whole input to be one valid stream, checks every checksum before returning any output and decodes concatenated gzip members under one `max_output`. A malformed later member discards the whole result, so it suits bounded protocol payloads. `.{ ignore_trailing = true }` stops after the first stream and ignores the bytes after it. Zlib preset dictionaries are not supported.

## Sync-flushed protocol messages

`.MESSAGE` is raw blocks that end at a sync-flush boundary, with the final four bytes omitted. [WebSocket permessage-deflate](websocket.md) uses this form. `deflate` writes it and `inflate` restores the boundary and requires the complete message to end there. Only these calls take `dictionary` and `window_bits`.

```jai
packed := deflate(data, .MESSAGE, .{ dictionary = history, window_bits = 15 });
plain, error := inflate(packed, .MESSAGE, .{ dictionary = history, max_output = 1024 });
```

- Free successful outputs, and compressed results, with `free(plain.data)`.
- A failure returns no allocated result.
- A dictionary is borrowed. The encoder uses its last 32 KiB; the decoder requires it to fit the selected window.
- The output budget excludes history.
- Matches beyond the negotiated 8 to 15 bit window are rejected in both decoder paths.
- For context takeover, keep only the tail of earlier decompressed messages. Pass an empty dictionary to reset it.

This is a message-boundary API, not a decoder for arbitrary chunks.

## Algorithms

- **Inflate** (`inflate.jai`, `stream.jai`): a 64-bit bit buffer, one-level decode tables with sub-tables for long codes, and a `#no_abc` fast loop that runs while there are 8 input bytes and 274 bytes of output room. A fully checked loop takes over near either end, so truncated input and exact-size buffers are safe. Over-subscribed and incomplete codes are rejected.
- **Deflate** (`deflate.jai`, `huffman.jai`): hash chains over a 32 KiB window, lazy matching from level 4, and per-level tuning in `settings_for`. Each block is written as the smallest of stored, fixed or dynamic Huffman. Inputs over 1 GiB are compressed in independent segments.
- **Checksums** (`checksum.jai`): CRC-32 by slicing-by-8 over a compile-time table, and Adler-32 in 32-byte groups.

Run `benches/bench.jai` for numbers:

```sh
jacket bench --path stdlib/Extensions/Deflate
```

## Changing it

- Encoder tuning: `settings_for`, `BLOCK_TOKENS`, `WINDOW`. Judge ratio and speed on a real corpus, not only generated inputs.
- New container or option: `stream.jai` and the head and tail of `compress`. The public API lives only in `module.jai`, because fuzz discovery reads it.
- `.MESSAGE`: it shares the ordinary encoder and block decoder, so change `compress_blocks`, `inflate_blocks` and `module.jai`. `tests/sync.jai` covers history, boundaries and output limits.
- Decoder tables: an entry is `kind | value << 16 | codelen << 5 | total_bits`. Keep every index the `#no_abc` loop uses inside the table, and keep `FAST_OUTPUT_ROOM` at least as large as the longest write of `copy_match`.
- `cast(T) x << n` shifts in `x`'s type before casting. Parenthesize.
- `deflate_benches` emits one procedure per generated input and operation; extend that matrix for new workloads. Decompression cases prepare compressed input and scratch storage before the `for b` loop. Both native stb reference operations are separate cases.
- Tests: `tests/roundtrip.jai`, `vectors.jai`, `malformed.jai`, `limits.jai`, `conformance.jai`, and `stb.jai` (native only). `conformance.jai` inflates streams whose outcome another implementation decided: the `inf` cases of zlib's coverage test (v1.3.1), Go's `compress/flate` test streams, and streams that Python's zlib makes and damages (every block type, gzip headers and member runs, bad checksums, cut and trailing data). It checks that each is accepted with the same length, CRC-32 and Adler-32, or rejected with the same kind of error. `tools/deflate_conformance/fetch.py` pins the sources and writes the cases; `jacket test` runs it when they are missing. `#no_abc` code does not trap out-of-bounds reads in the interpreter, so after touching the fast loop also run natively with `-sanitize address`.
- Fuzz: `PYTHONPATH=tools python3 tools/fuzz/stdlib_fuzz.py Extensions/Deflate --count 500`.
