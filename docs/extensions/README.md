# Stdlib extensions (`stdlib/Extensions/`)

`stdlib/Extensions/` holds the modules that only Jacket has. Import them with the `Extensions/` prefix:

```jai
#import "Extensions/Uuid";
#import "Extensions/WebGPU";
```

| Module | What it is for | Docs |
| --- | --- | --- |
| `Embedded` | The runtime, memory maps, `@Section`, volatile access, flash images and boards for programs with no OS | [embedded](embedded.md) |
| `Time` | Civil time, exact instants, TZif zones and calendar-aware spans | [time](time.md) |
| `Archive` | bounded ZIP/ZIP64 and TAR codecs, CRC checks and safe extraction | [archive](archive.md) |
| `Build_Profile` | the build profile a build was started with, and `apply_build_profile` for a workspace a metaprogram creates | [build-profile](build-profile.md) |
| `Environment` | reading environment variables, UTF-8 on every platform, and the temporary directory | — |
| `Member_Overlays` | members the bindings generator adds to a record, laid over one it has | [native bindings](../tools/native-bindings.md) |
| `Testing` | `@test` procedures, checks, subtests and a leak-checking allocator, run by `jacket test` | [testing](testing.md) |
| `Fuzz` | deterministic argument generators and procedure fuzz runners | [stdlib fuzzing](../tools/stdlib-fuzzing.md) |
| `Args` | typed, compile-time-generated command-line parser (clap-like); `jaifmt` uses it | [args](args.md) |
| `Regex` | Rust-`regex` syntax and semantics, linear time; `Regex.Static` patterns give typed groups | [regex](regex.md) |
| `Toml` | TOML 1.1 values, parsing and semantic writing; formatter configuration | [toml](toml.md), [typed](toml-typed.md) |
| `Uuid` | RFC 9562 UUID parsing, formatting, v3/v4/v5/v7 generation and Json field handlers | [uuid](uuid.md) |
| `Gltf` | glTF/GLB typed codecs, bounded resources and core validation | [gltf](gltf.md) |
| `Csv` | Streaming CSV records, bounded writing and typed rows | [csv](csv.md) |
| `Json` | `to_json`/`from_json` generated from your types and `@json` notes | [json](json.md) |
| `Protobuf` | binary protobuf: types, encoders and decoders generated at compile time from a `.proto` schema | [protobuf](protobuf.md) |
| `Variant` | tagged union with named cases and a `which` tag: `variant`, `set`, `get_pointer`, equality, printing; Json encodes it | [variant](variant.md) |
| `Image` | decode PNG, JPEG, QOI, BMP, PNM and ICO entries; encode PNG, QOI, BMP and PPM; convert, resize, crop, flip, rotate | [image](image.md) |
| `Deflate` | DEFLATE compression with zlib and gzip framing, CRC-32 and Adler-32 | [deflate](deflate.md) |
| `Audio_Stream` | bounded, seekable decoding of WAV (PCM, IMA ADPCM) and Ogg Vorbis files into `s16` frames, with Vorbis tags; `@experimental` | [audio-stream](audio-stream.md) |
| `Audio_Output` | buffered audio output with a producer callback or ring, and pause and seek that take effect at once; no device needed; `@experimental` | [audio-output](audio-output.md) |
| `Audio_Device` | SDL3 playback device for `Audio_Output`; `@experimental` | [audio-output](audio-output.md) |
| `Vt` | sans-IO streaming DEC ANSI parser with UTF-8, CSI, OSC and DCS callbacks | [vt](vt.md) |
| `Pty` | nonblocking pseudoterminal sessions on macOS and Linux: spawn, read, write, resize, reap; `@experimental` | [pty](pty.md) |
| `Iprof_Trace` | records Iprof zones as nested per-frame timelines and saves/loads them in a small binary format (`.jipt`); `@experimental` | [iprof-trace](iprof-trace.md) |
| `Meow_Portable` | `hash_bytes`: the Meow hash in portable scalar code, same lanes as `meow_hash` on CPUs without AES-NI; `@experimental` | — |
| `Assets` | `load_asset`: a program's files from disk natively, over `fetch` in the playground | [assets](assets.md) |
| `Grpc` | TLS HTTP/2 RPC client/server, all four modes and typed generated services | [gRPC](grpc.md), [independent interop](../tools/grpc-interop.md) |
| `WebSocket` | RFC 6455 messages, permessage-deflate and fiber client/server upgrades | [websocket](websocket.md) |
| `Http` | sans-IO HTTP/1.x codec, plus a fiber server and client | [codec](http-codec.md), [server](http-server.md), [client](http-client.md), [HTTP/2](http2.md) |
| `SIMD` | portable fixed-width vectors | [simd](simd.md) |
| `Color` | typed sRGB, linear, Oklab, Oklch, HSV and HSL colors, hex codes, perceptual mixing and alpha compositing | [color](color.md) |
| `Ease` | easing curves, CSS cubic-bezier and steps, tweens, frame-rate-independent damping and springs | [ease](ease.md) |
| `Geometry` | shapes, ray casts, overlaps, closest points and view-frustum tests in 2D and 3D, on top of Linear | [geometry](geometry.md) |
| `Linear` | game math after glam: `Vec3`, `Mat4`, `Quat`, affine transforms, cameras and projections, generic over size and element type | [linear](linear.md) |
| `Spatial` | uniform grid and bounding volume tree: area, radius, ray and frustum queries over boxes | [spatial](spatial.md) |
| `Noise` | seeded gradient, simplex, value and cellular noise in 1D to 4D, fractal layers, domain warping, tileable forms and integer hashing | [noise](noise.md) |
| `Pack` | half floats, normalized integers, RGB10A2, R11G11B10F, RGB9E5, octahedral vectors, smallest-three quaternions and a bit packer | [pack](pack.md) |
| `Mimalloc` | mimalloc as a `context.allocator`, with private heaps released in one call; macOS and Linux | [mimalloc](mimalloc.md) |
| `Tlsf` | constant-time two-level segregated fit allocator over memory you provide, with an optional lock | [tlsf](tlsf.md) |
| `Frame_Arena` | fixed-capacity per-frame bump arena, and a double-frame pair that keeps the previous frame alive | [frame-arena](frame-arena.md) |
| `Stack_Allocator` | LIFO allocator with `mark` and `rewind` | [stack-allocator](stack-allocator.md) |
| `Simple_Package` | `free_package` for a read `Load_Package` | [simple-package](simple-package.md) |
| `Android_App` | An Android native activity's window, assets and system log, on top of `Android` | [android-app](android-app.md) |
| `File_Map` | `unmap_entire_file` for a file read with `map_entire_file_start` | [file-map](file-map.md) |
| `File_Ops` | `file_truncate`, `file_sync`, `sync_directory` and the atomic `replace_file` | [file-ops](file-ops.md) |
| `Directory_List` | sorted relative folder listings that can stop early and say why they failed | [directory-list](directory-list.md) |
| `Md5` | MD5 as 16 raw bytes, with an incremental interface | [md5](md5.md) |
| `Hash_Map` | opt-in SwissTable hash map: single-key, 16-slot SIMD group probing | [hash-map](hash-map.md) |
| `Utf8` | strict UTF-8 decode, encode and validation | — |
| `Byte_Search` | vectorized `memchr`/`memmem` | [byte-search](byte-search.md) |
| `Jai_Format` | the formatter behind `jaifmt` and the playground's Format button | [jaifmt](../tools/jaifmt.md) |
| `WebGPU` | the standard `webgpu.h` API: wgpu-native natively, the page's WebGPU in the playground | [webgpu](webgpu.md) |
| `Unicode_Text` | UCD 17.0.0 normalization and extended grapheme, word and sentence boundaries | [unicode-text](unicode-text.md) |
| `Text_Buffer` | piece-table text buffer with lines, undo and redo, grapheme and word movement | [text-buffer](text-buffer.md) |
| `UI` | native windows with our own WebGPU rendering, FreeType text, layout and a retained widget tree built once and updated by signals, with `for` containers; headless for tests | [ui](ui.md), [editor example](../../examples/editor/README.md) |
| `Desktop` | native menus, file dialogs and IME composition for `Window_Creation` windows on macOS and Windows; `@experimental` | [desktop](desktop.md) |
| `SDL3` | the SDL3 C API (`SDL` stays SDL2) | [sdl3](sdl3.md) |
| `Raylib` | raylib 6.2: windows, input, 2D and 3D drawing, text, models, shaders and audio, with raylib's C names | [raylib](raylib.md) |
| `Io` | fibers, channels, TCP, files, deadlines over a completion engine | [io-engine](io-engine.md) |
| `Io_Uring` | Linux io_uring bindings and a `Ring` helper | [io-uring](io-uring.md) |
| `Tls` | TLS 1.2/1.3 on vendored mbedTLS over any `Io.Reader`/`Io.Writer` | [tls](tls.md) |
| `Service` | compile-time services: long-lived worker programs `#run` code asks (pending answers in the editor) | [service](service.md) |
| `Postgres` | PostgreSQL client on fibers: TLS, SCRAM(-PLUS)/MD5 auth, extended and simple queries, text and binary codecs | [postgres](postgres.md) |
| `Web` | static sites: compile-time HTML templates, components, a parallel page writer and link check; `jacket doc`'s theme | [web](web.md) |
| `String_Literal` | the source location of a byte of a string literal's value, for exact compile-time error spans | [string-literal](string-literal.md) |
| `Wasi_Runtime` | C library entry points and `_start` for `-os wasm`; jaic adds it itself | [wasm target](../native/wasm-target.md) |

Compiler behaviour that goes beyond the language: [untyped float constants are float64, and variables declared from one are float32](float-locals.md); [distinct types that take other integers as their own bits with `#from`](distinct-from.md).

## Conventions of Io, Tls, Http and Json

Procedures in these modules follow the same rules, so code that uses one reads like code that uses the others.

- **Handles by value, stateful objects by pointer.** By value: `Tcp_Stream`, `Tcp_Listener`, `Fiber_Handle`, `Io.Reader`, `Io.Writer`. By pointer: `*Io_File`, `*Tls_Stream`, `*Channel(T)`, `*Client`, `*Parser`, and the like.
- **Type first for free decoders, receiver first for methods.** `from_json(T, text)`, but `Io.read_json(reader, T)`.
- **`close(x, now := false)`.** It waits for pending work. `now = true` closes at once. `defer close(x)` is always safe.
- **Value plus error.** `value, error := f(...)`. On success the error's `kind` is `.NONE`. On failure the value is zero. `error_text(error)` gives one log line.
- **Who frees.** Results come from `context.allocator` and belong to you. Text from `error_text` is in temporary storage.
- **Milliseconds.** Every duration is an integer number of milliseconds. A negative value (`Io.NO_DEADLINE`) means no limit.
- **Diagnostics.** Each module has at most one `<module>_statistics()`, meant for tests only.

## Changing it

- **New module.** Add `stdlib/Extensions/<Name>/module.jai`, a row in the table above, and a page here if the module needs design notes. Nothing in the compiler lists modules. Tests enumerate modules as `Extensions/<Name>` in `tests/compiler/stdlib-targets.txt`.
- **Compiler-backed type.** Add a name to `jaic_type` in `sema/expr/idents.rs`. Programs name it with `#jaic_type name`, as with C's `long double` (`#jaic_type long_double`).
- **Names.** Do not reuse a name that `stdlib/` declares. Those names belong in `stdlib/`.
- **Module lookup.** `#import "Extensions/Uuid"` is a module name containing a `/`. It is joined onto each search directory (`find_module_in` in `crates/jaic/src/sema/modules.rs`). `Extensions/` itself is not searched, so `#import "Uuid";` fails with a help line that names the right import.
- **Editor help.** An unknown identifier that an extension declares gets the import as a quick fix, and `#import "` completion lists the folder.
- **Conventions.** Keep helpers below `#scope_module`. Record public renames in the `Breaking changes` table of `CHANGELOG.md`.
