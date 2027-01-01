# Stdlib extensions (`stdlib/Extensions/`)

`stdlib/Extensions/` holds the modules that only Jacket has, imported with the `Extensions/` prefix, and [organization](organization.md) says how they're laid out:

```jai fragment
#import "Extensions/Uuid";
#import "Extensions/WebGPU";
```

| Module | What it is for | Docs |
| --- | --- | --- |
| `Embedded` | The runtime, memory maps, `@Section`, volatile access, flash images and boards for programs with no OS | [embedded](embedded.md) |
| `Time` | Civil time, exact instants, TZif zones and calendar-aware spans | [time](time.md) |
| `Archive` | bounded ZIP/ZIP64 and TAR codecs, CRC checks and safe extraction | [archive](archive.md) |
| `Build_Profile` | the build profile a build was started with, and `apply_build_profile` for a workspace a metaprogram creates | [build-profile](build-profile.md) |
| `System` | environment variables, running programs with captured output and exit status, shared libraries, host and user name | [system](system.md) |
| `Testing` | `@test` procedures, checks, subtests and a leak-checking allocator, run by `jacket test` | [testing](testing.md) |
| `Fuzz` | deterministic argument generators and procedure fuzz runners | [fuzz](fuzz.md) |
| `Reflect` | notes read into your own structs, checked at compile time | [reflect](reflect.md) |
| `Args` | typed, compile-time-generated command-line parser (clap-like); `jaifmt` uses it | [args](args.md) |
| `Regex` | Rust-`regex` syntax and semantics, linear time; `Regex.Static` patterns give typed groups | [regex](regex.md) |
| `Toml` | TOML 1.1 values, parsing and semantic writing; formatter configuration | [toml](toml.md), [typed](toml-typed.md) |
| `Uuid` | RFC 9562 UUID parsing, formatting, v3/v4/v5/v7 generation and Json field handlers | [uuid](uuid.md) |
| `Gltf` | glTF/GLB typed codecs, bounded resources and core validation | [gltf](gltf.md) |
| `Csv` | Streaming CSV records, bounded writing and typed rows | [csv](csv.md) |
| `Json` | `to_json`/`from_json` generated from your types and `@Json` notes | [json](json.md) |
| `Protobuf` | binary protobuf: types, encoders and decoders generated at compile time from a `.proto` schema | [protobuf](protobuf.md) |
| `Variant` | tagged union with named cases and a `which` tag: `variant`, `set`, `get_pointer`, equality, printing; Json encodes it | [variant](variant.md) |
| `Image` | decode PNG, JPEG, QOI, BMP, PNM, GIF and ICO entries; encode PNG, QOI, BMP and PPM; convert, resize, crop, flip, rotate | [image](image.md) |
| `Deflate` | DEFLATE compression with zlib and gzip framing, CRC-32 and Adler-32 | [deflate](deflate.md) |
| `Audio` | buffered audio output with pause and seek that take effect at once, an SDL3 playback device, and bounded, seekable decoding of WAV (PCM, IMA ADPCM) and Ogg Vorbis files; `@experimental` | [audio](audio.md) |
| `Vt` | sans-IO streaming DEC ANSI parser with UTF-8, CSI, OSC and DCS callbacks | [vt](vt.md) |
| `Iprof_Trace` | records Iprof zones as nested per-frame timelines and saves/loads them in a small binary format (`.jipt`); `@experimental` | [iprof-trace](iprof-trace.md) |
| `Assets` | `load_asset`: a program's files from disk natively, over `fetch` in the playground | [assets](assets.md) |
| `Storage` | what a program saves for its user, as bytes under names: files natively, IndexedDB in a web page | [storage](storage.md) |
| `Grpc` | TLS HTTP/2 RPC client/server, all four modes and typed generated services | [grpc](grpc.md) |
| `WebSocket` | RFC 6455 messages, permessage-deflate and fiber client/server upgrades | [websocket](websocket.md) |
| `Udp` | non-blocking IPv4 UDP datagram sockets for games and discovery | [udp](udp.md) |
| `Http` | sans-IO HTTP/1.x codec, a fiber server, and a client that also runs in web pages | [codec](http-codec.md), [server](http-server.md), [client](http-client.md), [HTTP/2](http2.md) |
| `SIMD` | portable fixed-width vectors | [simd](simd.md) |
| `Color` | typed sRGB, linear, Oklab, Oklch, HSV and HSL colors, hex codes, perceptual mixing and alpha compositing | [color](color.md) |
| `Ease` | easing curves, CSS cubic-bezier and steps, tweens, frame-rate-independent damping and springs | [ease](ease.md) |
| `Geometry` | shapes, ray casts, overlaps, closest points and view-frustum tests in 2D and 3D, on top of Linear | [geometry](geometry.md) |
| `Linear` | game math after glam: `Vec3`, `Mat4`, `Quat`, affine transforms, cameras and projections, generic over size and element type | [linear](linear.md) |
| `Spatial` | uniform grid and bounding volume tree: area, radius, ray and frustum queries over boxes | [spatial](spatial.md) |
| `Noise` | seeded gradient, simplex, value and cellular noise in 1D to 4D, fractal layers, domain warping, tileable forms and integer hashing | [noise](noise.md) |
| `Pack` | half floats, normalized integers, RGB10A2, R11G11B10F, RGB9E5, octahedral vectors, smallest-three quaternions and a bit packer | [pack](pack.md) |
| `Allocators` | per-frame arenas, a stack allocator, a constant-time general allocator (`Tlsf`), object and handle pools, an offset allocator for GPU buffers, and mimalloc and rpmalloc 2.0 as a `context.allocator` | [allocators](allocators.md) |
| `Android_App` | An Android native activity's window, assets and system log, on top of `Android` | [android-app](android-app.md) |
| `iOS_App` | A UIKit app's entry point, Metal layer and unified log, on top of the Objective-C runtime | [ios-app](ios-app.md) |
| `File` | files, folders and paths: whole-file I/O that replaces atomically, streams, sorted listings and walks, copy, move, remove, temp files and memory mapping | [file](file.md) |
| `Digest` | MD5, SHA-1 and SHA-2 in Jai, CRC-32/32C, CRC-64, Adler-32, FNV-1a, xxHash and Meow, with one shape for one-shot, incremental and file digests | [digest](digest.md) |
| `Hash_Map` | opt-in SwissTable hash map: single-key, 16-slot SIMD group probing | [hash-map](hash-map.md) |
| `Text` | strict UTF-8, vectorized search, trim, split, join, replace, ASCII case and whole-number parsing | [text](text.md) |
| `Terminal` | a terminal emulator without a window: a screen grid and scrollback fed by a streaming VT parser, and a `Session` that runs a shell on a pseudoterminal (ConPTY on Windows) and encodes keys; `terminal_view` in `UI` paints it | [terminal](terminal.md) |
| `Font` | font files, FreeType glyphs in an atlas, HarfBuzz shaping with bidi and fallback, measuring, scalable SDF glyphs, embedding permissions and system font lists; runs on WebAssembly | [font](font.md) |
| `Jai_Format` | the formatter behind `jaifmt` and the playground's Format button | [jaifmt](../tools/jaifmt.md) |
| `WebGPU` | the standard `webgpu.h` API: wgpu-native natively, the page's WebGPU in the playground | [webgpu](webgpu.md) |
| `Unicode` | UCD 17.0.0 normalization, grapheme, word, sentence and line boundaries, bidirectional text and column widths | [unicode](unicode.md) |
| `Text_Buffer` | piece-table text buffer with lines, undo and redo, grapheme and word movement | [text-buffer](text-buffer.md) |
| `UI` | native windows with our own WebGPU rendering, text from `Font`, layout and a retained widget tree built once and updated by signals, with `for` containers; headless for tests | [ui](ui.md), [reactive](ui-reactive.md), [editor example](../../examples/editor/README.md) |
| `Desktop` | native menus, file dialogs and IME composition for `Window_Creation` windows on macOS and Windows; `@experimental` | [desktop](desktop.md) |
| `Io` | fibers, channels, TCP, UDP, files, deadlines over a completion engine | [io-engine](io-engine.md) |
| `Io_Uring` | Linux io_uring bindings and a `Ring` helper | [io-uring](io-uring.md) |
| `Tls` | TLS 1.2/1.3 on vendored mbedTLS over any `Io.Reader`/`Io.Writer` | [tls](tls.md) |
| `Service` | compile-time services: long-lived worker programs `#run` code asks (pending answers in the editor) | [service](service.md) |
| `Postgres` | PostgreSQL client on fibers: TLS, SCRAM(-PLUS)/MD5 auth, extended and simple queries, text and binary codecs | [postgres](postgres.md) |
| `Web` | static sites: compile-time HTML templates, components, a parallel page writer and link check; `jacket doc`'s theme | [web](web.md) |
| `String_Literal` | the source location of a byte of a string literal's value, for exact compile-time error spans | [string-literal](string-literal.md) |

The [C and C++ libraries](../tools/c-libraries.md) that `jacket dep` adds are imported as `Extensions/Bindings/<Name>`, [SDL3](sdl3.md) and [raylib](raylib.md) among them. Two pages describe compiler behaviour that goes beyond the language: [float locals](float-locals.md), where untyped float constants are float64 and variables declared from one float32, and [`#from`](distinct-from.md), where distinct types take other integers as their own bits.

## Conventions of Io, Tls, Http and Json

These modules follow the same rules, so code using one reads like code using the others. Handles such as `Tcp_Stream`, `Tcp_Listener`, `Fiber_Handle`, `Io.Reader` and `Io.Writer` go by value and stateful objects (`*Io_File`, `*Tls_Stream`, `*Channel(T)`, `*Client`, `*Parser`) by pointer. Free decoders take the type first, as in `from_json(T, text)`, and methods the receiver, as in `Io.read_json(reader, T)`. `close(x, now := false)` waits for pending work unless `now`, and `defer close(x)` is always safe.

A call returns a value and an error, `value, error := f(...)`, whose `kind` is `.NONE` on success, the value being zero on failure, and `error_text(error)` gives one log line. Results come from `context.allocator` and are yours, while `error_text`'s text is in temporary storage. Every duration is an integer number of milliseconds, a negative one (`Io.NO_DEADLINE`) meaning no limit, and a module has at most one `<module>_statistics()`, meant for tests only.
