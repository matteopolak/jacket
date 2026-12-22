# How Extensions are organized

`stdlib/Extensions/` holds the replacements for areas of the public stdlib that jaic builds its own way. New public API goes here and nowhere else; the public stdlib keeps its names and signatures. The modules are imported by path (`#import "Extensions/File";`), so the import says which `File` you get.

## Rules for a module

- **One module per area, complete.** If the area needs a path join, a temp folder or a byte search, the module has it. Code using it does not also import the public `File`, `File_Utilities`, `String` and the like for the same job.
- **Our own names and shapes.** The public names, signatures and layout are not copied.
- **Small and safe.** Few entry points; defaults that are correct (whole-file writes replace atomically, listings are sorted, text is UTF-8); failures returned as values.
- **Built on the platform.** A module uses the operating system or `Basic` primitives and does not wrap the public `File` or `String`.
- **Names for ending a lifetime.** `free` releases memory now; `close` shuts down a live or reusable resource.
- **Tests that need a scratch folder** make it with `Extensions/File`'s temp folders and delete it.

## The area replacements

| Area | Module | What it covers | Page |
| --- | --- | --- | --- |
| Files, folders, paths | `File` | whole-file reads and writes, streams, rename and replace, listing and walking, paths, temp files and folders, memory mapping, links, `glob`, standard places, `disk_space`, file locks | [file](file.md) |
| Hashing and checksums | `Digest` | MD5, SHA-1, SHA-2, CRC-32, CRC-32C, CRC-64, Adler-32, FNV-1a, xxHash, Meow, the fast table hashes, HMAC, HKDF, PBKDF2, constant-time `equal`, hex text, file digests | [digest](digest.md) |
| Strings and bytes | `Text` | UTF-8, search, trim, split, join, replace, ASCII case, strict number parsing and formatting | [text](text.md) |
| Process and host | `System` | environment variables, running programs with captured output and exit status, host and user name, process id | [system](system.md) |
| Time | `Time` | civil time, exact instants, zones, calendar-aware spans | [time](time.md) |
| Sorting numbers | `Radix_Sort` | stable radix sort of integers and floats, in place or as an order for other arrays | [radix-sort](radix-sort.md) |
| Hash tables | `Hash_Map` | a map with a `u64` hash; integers, enums, bools, pointers, strings and floats hash out of the box | [hash-map](hash-map.md) |
| Sockets and async I/O | `Io` | fibers, files, TCP, timeouts and cancellation | [io-engine](io-engine.md) |

`Hash_Map` hashes a struct or fixed-array key as its bytes only when it holds integers, enums and bools with no padding. Any other such key needs `hash` and `equal`, and the program does not compile without them.

`Uuid`, `Postgres` and `Hash_Map` use `Digest` for their hashes, and `Digest.digest_file` reads through `File`.

## Modules that stand alone

A format, a protocol or a library is not part of a regrouping: `Archive`, `Assets`, `Args`, `Csv`, `Deflate`, `Gltf`, `Grpc`, `Http`, `Image`, `Json`, `Postgres`, `Protobuf`, `Regex`, `Toml`, `Tls`, `Uuid`, `Variant`, `Vt`, `WebSocket`, `Web`, `Jai_Format`, `Raylib`, `SDL3`, `WebGPU`, `Wasi_Runtime`, `Embedded`, `Service`. The same goes for the math and layout family (`Linear`, `Geometry`, `Color`, `Ease`, `Noise`, `Spatial`, `Pack`, `SIMD`), the allocators (`Allocators`: arenas, a stack, `Tlsf` and mimalloc), the audio modules (`Audio`: output, device and file decoding), `Unicode` (large, with its own tables), `Pty`, `UI`, `Desktop` and `Bindings_Generator`.

## Not built

- **`File`:** the Windows code has been type-checked but not run. `disk_space`, the lock calls, the link calls, `set_modified`, `set_permissions` and `same_file` are compile errors on wasm.
- **`Digest`:** a streaming HMAC; BLAKE2 and BLAKE3 (they need their official C libraries bound through Bindings_Generator); a streaming XXH3 `Algorithm` (`xxh3` is a one-shot); the SHA-NI and Arm SHA instruction paths, which need a compile-time test for target features.
- **`System`:** process input and pipes (use `Process`); processor count (it is in `Io`).
- **Comparison sorting** (stable sort, partial sort, binary search) and **random numbers** (seeded generators, shuffles): each is one module, added when a program needs it.

## Moving an area

A move deletes the old module and moves every example, doc, test and doc comment that used it. It removes the deleted names from `crates/jacket/src/doc/since.tsv`, updates `stdlib/Extensions/README.md` and adds one CHANGELOG line.
