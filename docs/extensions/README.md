# Standard library extensions

These are the modules that only Jacket has. Import them with the `Extensions/` prefix:

```jai fragment
#import "Extensions/Uuid";
#import "Extensions/WebGPU";
```

## Files, processes and the system

| Module | Use it to | Guide |
| --- | --- | --- |
| `File` | read, write, list, copy and watch over files, folders and paths | [file](file.md) |
| `System` | environment variables, run programs and capture output, shared libraries, host and user name | [system](system.md) |
| `Archive` | read and write ZIP and TAR files safely | [archive](archive.md) |
| `Deflate` | compress and decompress gzip, zlib and DEFLATE; CRC-32 | [deflate](deflate.md) |
| `Assets` | load a program's files, natively or over `fetch` in a browser | [assets](assets.md) |
| `Storage` | save a program's data for its user, in files or a browser's IndexedDB | [storage](storage.md) |

## Text and data formats

| Module | Use it to | Guide |
| --- | --- | --- |
| `Json` | convert your structs to JSON and back | [json](json.md) |
| `Toml` | read and write TOML configuration | [toml](toml.md), [typed](toml-typed.md) |
| `Csv` | read and write CSV rows | [csv](csv.md) |
| `Protobuf` | binary Protocol Buffers from a `.proto` schema | [protobuf](protobuf.md) |
| `Args` | command-line options and subcommands from a struct | [args](args.md) |
| `Regex` | regular expressions with linear-time matching | [regex](regex.md) |
| `Text` | search, split, trim, replace and parse strings; UTF-8 | [text](text.md) |
| `Unicode` | normalization, character, word and line boundaries, right-to-left text, widths | [unicode](unicode.md) |
| `String_Literal` | point a compile-time error at a byte inside a string literal | [string-literal](string-literal.md) |

## Network and databases

| Module | Use it to | Guide |
| --- | --- | --- |
| `Http` | HTTP server and client, also in web pages | [server](http-server.md), [client](http-client.md), [HTTP/2](http2.md), [codec](http-codec.md) |
| `WebSocket` | WebSocket clients and servers | [websocket](websocket.md) |
| `Grpc` | gRPC clients and servers | [grpc](grpc.md) |
| `Postgres` | PostgreSQL client | [postgres](postgres.md) |
| `Tls` | TLS encryption over any stream | [tls](tls.md) |
| `Udp` | UDP datagrams for games and discovery | [udp](udp.md) |

## Concurrency

| Module | Use it to | Guide |
| --- | --- | --- |
| `Io` | fibers, async TCP, UDP and file IO, channels, timeouts | [io-engine](io-engine.md) |
| `Io_Uring` | raw Linux io_uring | [io-uring](io-uring.md) |
| `Service` | long-running helper programs that compile-time code can ask | [service](service.md) |

## Data structures, memory and numbers

| Module | Use it to | Guide |
| --- | --- | --- |
| `Hash_Map` | a fast hash map | [hash-map](hash-map.md) |
| `Allocators` | arenas, pools, a general-purpose allocator, mimalloc and rpmalloc | [allocators](allocators.md) |
| `Text_Buffer` | the editable text of an editor, with undo | [text-buffer](text-buffer.md) |
| `Variant` | tagged unions | [variant](variant.md) |
| `Time` | dates, timestamps, time zones and calendar arithmetic | [time](time.md) |
| `Uuid` | generate and parse UUIDs | [uuid](uuid.md) |
| `Digest` | MD5, SHA, CRC, xxHash, HMAC and key derivation | [digest](digest.md) |
| `SIMD` | portable vector instructions and CPU detection | [simd](simd.md) |

## Games and graphics

| Module | Use it to | Guide |
| --- | --- | --- |
| `Linear` | vectors, matrices, quaternions and cameras | [linear](linear.md) |
| `Geometry` | intersections, ray casts and frustum tests | [geometry](geometry.md) |
| `Spatial` | find what's near or under a ray: grids and bounding volume trees | [spatial](spatial.md) |
| `Noise` | procedural noise and hashing | [noise](noise.md) |
| `Ease` | easing curves, tweens and springs | [ease](ease.md) |
| `Color` | colour spaces, hex codes, mixing | [color](color.md) |
| `Pack` | pack floats and vectors into small GPU formats | [pack](pack.md) |
| `Image` | decode, encode and resize PNG, JPEG and other images | [image](image.md) |
| `Font` | load fonts, shape and measure text, render glyphs | [font](font.md) |
| `Audio` | play sound and decode WAV and Ogg Vorbis | [audio](audio.md) |
| `WebGPU` | GPU rendering and compute, natively and in a browser | [webgpu](webgpu.md) |
| `Gltf` | load and save glTF 3D models | [gltf](gltf.md) |

## User interfaces and platforms

| Module | Use it to | Guide |
| --- | --- | --- |
| `UI` | desktop user interfaces: windows, widgets, layout and themes | [ui](ui.md), [widgets](ui-widgets.md), [how it updates](ui-reactive.md) |
| `Desktop` | native menus, file dialogs and input methods | [desktop](desktop.md) |
| `Web` | generate static websites | [web](web.md) |
| `Terminal` | a terminal emulator and shell session | [terminal](terminal.md) |
| `Vt` | parse terminal escape sequences | [vt](vt.md) |
| `Android_App` | a native Android app's window, assets and log | [android-app](android-app.md) |
| `iOS_App` | an iOS app's entry point, Metal layer and log | [ios-app](ios-app.md) |
| `Embedded` | programs with no operating system: boards, memory maps and firmware images | [embedded](embedded.md) |

## Testing and tooling

| Module | Use it to | Guide |
| --- | --- | --- |
| `Testing` | unit tests, snapshots and property tests | [testing](testing.md) |
| `Fuzz` | run a procedure on generated input | [fuzz](fuzz.md) |
| `Iprof_Trace` | record profiler zones frame by frame | [iprof-trace](iprof-trace.md) |
| `Build_Profile` | find out which build profile was chosen | [build-profile](build-profile.md) |
| `Reflect` | read your own notes on structs at compile time | [reflect](reflect.md) |
| `Jai_Format` | the formatter behind `jaifmt` | [jaifmt](../tools/jaifmt.md) |

The [C and C++ libraries](../tools/c-libraries.md) that `jacket dep` adds are imported as `Extensions/Bindings/<Name>`, [SDL3](sdl3.md) and [raylib](raylib.md) among them. [Comparisons](comparisons.md) measures some of these modules against other libraries.

## Conventions of Io, Tls, Http and Json

These modules follow the same rules, so code using one reads like code using the others. Handles such as `Tcp_Stream`, `Tcp_Listener`, `Fiber_Handle`, `Io.Reader` and `Io.Writer` go by value and stateful objects (`*Io_File`, `*Tls_Stream`, `*Channel(T)`, `*Client`, `*Parser`) by pointer. Free decoders take the type first, as in `from_json(T, text)`, and methods the receiver, as in `Io.read_json(reader, T)`. `close(x, now := false)` waits for pending work unless `now`, and `defer close(x)` is always safe.

A call returns a value and an error, `value, error := f(...)`, whose `kind` is `.NONE` on success, the value being zero on failure, and `error_text(error)` gives one log line. Results come from `context.allocator` and are yours, while `error_text`'s text is in temporary storage. Every duration is an integer number of milliseconds, a negative one (`Io.NO_DEADLINE`) meaning no limit, and a module has at most one `<module>_statistics()`, meant for tests only.
