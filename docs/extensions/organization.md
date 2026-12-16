# How Extensions should be organized

Extensions are where jaic remakes stdlib areas the way we want them: one module per area, a small surface that is hard
to misuse, and nothing that sends you back to the public stdlib. New public API goes only here; the public stdlib keeps
its names and signatures.

This page is the plan. Status is at the bottom.

## Rules for a module

- **One module per area, complete.** If the area needs a path join, a temp folder or a byte search, the module has it.
  Code using it never imports `File`, `File_Utilities`, `String` and the like for the same job.
- **Our own names and shapes.** No copying of the public names, signatures or layout.
- **Small and safe.** Few entry points, defaults that are correct (whole-file writes replace atomically, listings are
  sorted, text is UTF-8), failures returned as values.
- **Built on the platform, not on the public stdlib's helpers.** A module may use the operating system or `Basic`
  primitives; it does not wrap `File` or `String`.

## Today's modules and what they overlap

Domain modules (a format, a protocol, a library) stand alone and are not part of the regrouping: `Archive`, `Args`,
`Csv`, `Deflate`, `Gltf`, `Grpc`, `Http`, `Image`, `Json`, `Postgres`, `Protobuf`, `Regex`, `Toml`, `Tls`, `Uuid`,
`Variant`, `Vt`, `WebSocket`, `Web`, `Jai_Format`, `Raylib`, `SDL3`, `WebGPU`, `Wasi_Runtime`, `Embedded`, `Service`.
`UI`, `Bindings_Generator` and `Desktop` are out of scope here.

Modules that overlap a public area:

| Area (public stdlib) | Extensions modules today | Gap |
| --- | --- | --- |
| Files, directories, paths (`File`, `File_Utilities`) | `File_Map`; `File_Ops`, `Directory_List` (landing on main); `Io` has its own async file layer | whole-file I/O, streams, paths, temp files and folders, walking, mapping are split across three places |
| Hashing (`Hash`, `md5`, `meow_hash`, `Crc`, `xxHash`) | `Meow_Portable`; `Md5` (landing on main); `Noise` has an integer hash; `Uuid` hashes for v3/v5 | no CRCs or checksums in Extensions; hashes are scattered |
| Text and strings (`String`, `Basic` string helpers) | `Utf8`, `Byte_Search`, `Unicode_Text`, `Text_Buffer`, `String_Literal` | trim, split, case, parse and format helpers are only in the public `String` |
| Unicode (`Unicode`) | `Unicode_Text`, `Utf8` | two places for code point work |
| Time (`Basic` time calls) | `Time` | already a full replacement |
| Process, system, environment (`Process`, `System`) | `Environment` (read-only), `Pty` | no process spawn, exit status, working directory or system info |
| Sockets (`Socket`) | `Io` (net), `Tls`, `Http` | `Io` is the replacement; the public `Socket` needs no patch |
| Sorting, maps (`Sort`, `IntroSort`, `RadixSort`, `Hash_Table`) | `Hash_Map` | no sort module |
| Allocation (`Pool`, `Flat_Pool`, `Default_Allocator`) | `Mimalloc`, `Tlsf`, `Frame_Arena`, `Stack_Allocator` | one family already; fine as is |
| Packages (`Simple_Package`) | `Simple_Package` | a single function; stays as it is |
| Math and numeric layouts (`Math`, `Float16`, `Srgb`) | `Linear`, `Geometry`, `Color`, `Ease`, `Noise`, `Spatial`, `Pack`, `SIMD` | already grouped by purpose |

## Proposed module list

The four new modules share names with public stdlib modules (`File`, `Text`, `System`; `Digest` is new). That is fine: an
Extensions module is imported by its path (`#import "Extensions/File";`), so the import says which one you get.

Merge:

1. **`File`** (replaces `File_Ops`, `Directory_List`, `File_Map` and `Environment`'s `temp_directory`; `Io`'s
   blocking helpers should call it instead of keeping copies). Whole-file read and write (write replaces atomically), streams,
   truncate, sync, rename and replace, remove, listing and recursive walking (sorted, no cycles through links), path
   joins and splitting, temp files and temp folders that clean up, and memory mapping with a release that matches the
   map. Exposes no handle type from `File`.
2. **`Digest`** (replaces `Md5` and `Meow_Portable`; absorbs the useful parts of public `Hash`, `md5`, `meow_hash`, `Crc` and
   `xxHash`). Every fixed-size summary of data, in one shape. MD5, SHA-1 and SHA-2 are written in Jai: they have no
   secret-dependent branches or lookups, so the plain code is constant-time, and it runs on every target including
   wasm and the interpreter. Where the CPU has hash instructions (x86 SHA-NI, Arm SHA1/SHA2 and SHA512) they are used,
   chosen at compile time by target features, with the portable code as the path otherwise. mbedTLS, through
   generated bindings, is used only for the keyed and secret-comparing parts: HMAC, HKDF and the constant-time
   `equal`. BLAKE2 and BLAKE3 call their official C libraries, and are included only if worth the extra library.
   Checksums (CRC-32, CRC-32C, Adler-32) and fast hashes (Meow, xxHash, FNV, `fx_hash`) are Jai. The Jai `Md5` that is
   landing stays as the portable MD5 and moves in. `Hash_Map` and encryption stay out. Password hashing is not a
   digest; if it is ever added it comes from Argon2's official C library. Published vectors (NIST, RFC) move with the
   code.
3. **`Text`** (absorbs `Utf8` and `Byte_Search`; adds trim, split, join, case, number parse and format that do not
   exist in the Extensions today). `Unicode_Text` stays separate: it is large and has its own data tables.
4. **`System`** (absorbs `Environment`; adds process spawn with pipes, exit status, working directory, host
   information). `Pty` stays separate.

Keep as is: `Time`, `Io`, `Hash_Map`, the allocators, the math family, every domain module.

Add later, only if needed: `Sorting` (stable sort, partial sort, binary search) and `Random` (seeded generators and
shuffles), each as one module.

## The `File` surface

Shipped: see [file.md](file.md) for every procedure and what it promises. The design differs from the first proposal in
a few places, because the code showed what was needed:

- `Info` has `kind`, `size` and `modified_ns` (nanoseconds since 1970), not an `Instant`: the module has no dependency on
  `Time`.
- `remove` became `erase`, because `remove` is a language keyword; `remove_temp_file` and `remove_temp_dir` are separate
  names, because a name cannot be overloaded.
- `Walk_Options` keeps two hidden-name switches (`skip_hidden_files`, `skip_hidden_directories`), as `seek` needs hidden
  files but not hidden folders.
- Stream writes are `write` (bytes) and `write_string`; the whole-file ones are `write_all` and `write_text`.
- `Simple_Package`'s `free_package` is not a file operation and stays where it is.

Not built yet, in the order they would be wanted: `copy` that keeps permissions, `set_modified`, `set_permissions`,
`same_file`, links (`link`, `read_link`), `glob`, `disk_space`, advisory `lock`, `home_directory`, `config_directory`,
`cache_directory`, `executable_path`. Each is one procedure over the backend and can be added without changing what is
there.

## Proposed `Digest` surface

One shape for every algorithm, whichever side implements it. `Algorithm` names them; each has a result type of fixed size, so a digest can never be
the wrong length. MD5 and SHA-1 are marked `weak` in their docs: they are here for formats and protocols that need
them, not for security. Every digest's doc also says two things: it is not for storing passwords, and it is not a MAC
(a digest of key and data is not authentication); use `hmac`.

### Where each part comes from

| Part | Source |
| --- | --- |
| MD5, SHA-1, SHA-224/256/384/512, SHA-512/256 | Jai, portable; SHA-NI (x86) and Arm SHA1/SHA2/SHA512 paths chosen at compile time |
| HMAC, HKDF, `equal` (constant-time compare) | mbedTLS (PSA MAC and key-derivation calls, constant-time memcmp), through generated bindings |
| BLAKE2B, BLAKE2S, BLAKE3 (optional) | The official C libraries, bound with Bindings_Generator |
| CRC-32, CRC-32C, Adler-32, `fx_hash`, `xxh3`, `xxh64`, `fnv1a`, `meow`, `combine` | Jai, in this module |

Bindings come only from the real headers through Bindings_Generator and are never edited by hand. `Extensions/Tls`
binds only the handshake today, so the MAC, key-derivation and constant-time headers are added to the generator's
input; nothing is written into `bindings.jai` by hand.

### Types

| Name | Doc |
| --- | --- |
| `Algorithm` | `MD5`, `SHA1`, `SHA224`, `SHA256`, `SHA384`, `SHA512`, `SHA512_256`, `BLAKE2B`, `BLAKE2S`, `BLAKE3`, `CRC32`, `CRC32C`, `ADLER32`, `MEOW`, `XXH32`, `XXH64`, `XXH3`, `FNV1A_32`, `FNV1A_64`. |
| `Sum :: struct ($N: int)` | A fixed-size result: `bytes: [N] u8`. `Sum(16)` for MD5, `Sum(32)` for SHA-256, `Sum(4)` for CRC-32. |
| `Md5_Sum`, `Sha1_Sum`, `Sha256_Sum`, `Sha512_Sum`, `Blake3_Sum`, `Crc32_Sum`, ... | One alias per algorithm, so signatures read plainly. |
| `Hasher` | Running state for one algorithm. `Hasher(MD5)` and the rest are generated per algorithm, with no heap use. |
| `Keyed_Hasher` | Running state for HMAC over a chosen `Algorithm`. |
| `Blake3_Mode` | `HASH`, `KEYED` (32-byte key), `DERIVE_KEY` (context string). |

### One shot

| Signature | Doc |
| --- | --- |
| `digest :: ($A: Algorithm, data: [] u8) -> Sum_Of(A)` | The digest of `data` with algorithm `A`. |
| `digest :: ($A: Algorithm, text: string) -> Sum_Of(A)` | Same, for a string. |
| `digest_file :: ($A: Algorithm, path: string) -> Sum_Of(A), bool` | Streams a file through the hasher in fixed blocks; uses `Extensions/File`, never reads it all at once. |
| `checksum :: ($A: Algorithm, data: [] u8, seed := 0) -> u64` | For the 32- and 64-bit algorithms (CRC, Adler, xxHash, FNV), the value as an integer; `seed` continues an earlier value. |
| `equal :: (a: Sum($N), b: Sum(N)) -> bool` | Constant-time comparison, for secrets and MACs. |

### Incremental

| Signature | Doc |
| --- | --- |
| `begin :: ($A: Algorithm) -> Hasher(A)` | Starts a digest. |
| `update :: (h: *Hasher, data: [] u8)` / `update :: (h: *Hasher, text: string)` | Feeds bytes; any split gives the same result as one call. |
| `finish :: (h: *Hasher) -> Sum_Of(A)` | Ends the digest. Using the hasher again is a checked error until `reset`. |
| `reset :: (h: *Hasher)` | Starts over with the same algorithm. |
| `copy :: (h: Hasher) -> Hasher` | A snapshot, for hashing a shared prefix once. |
| `size_of :: ($A: Algorithm) -> int` | Result size in bytes (`16` for MD5). |
| `block_size_of :: ($A: Algorithm) -> int` | Input block size, as HMAC needs. |
| `is_cryptographic :: ($A: Algorithm) -> bool` | False for checksums and fast hashes. |

### Seeds, keys and modes

| Signature | Doc |
| --- | --- |
| `begin :: ($A: Algorithm, seed: u64)` | Seeded start for xxHash and Meow. |
| `begin_blake3 :: (mode: Blake3_Mode, key_or_context: [] u8 = .[]) -> Hasher(BLAKE3)` | Keyed or key-deriving BLAKE3. |
| `finish_extended :: (h: *Hasher(BLAKE3), out: [] u8)` | BLAKE3 and BLAKE2 output of any length. |

### Keyed digests

| Signature | Doc |
| --- | --- |
| `hmac :: ($A: Algorithm, key: [] u8, data: [] u8) -> Sum_Of(A)` | HMAC; the algorithm must be cryptographic. |
| `begin_hmac :: ($A: Algorithm, key: [] u8) -> Keyed_Hasher(A)` | Incremental HMAC; `update` and `finish` work on it too. |
| `hkdf_extract :: ($A: Algorithm, salt: [] u8, input_key: [] u8) -> Sum_Of(A)` | HKDF step one: a pseudorandom key. |
| `hkdf_expand :: ($A: Algorithm, prk: Sum_Of(A), info: [] u8, out: [] u8) -> bool` | HKDF step two; false when `out` is longer than 255 times the digest size. |
| `hkdf :: ($A: Algorithm, salt: [] u8, input_key: [] u8, info: [] u8, out: [] u8) -> bool` | Both steps in one call. |

### Text

| Signature | Doc |
| --- | --- |
| `to_hex :: (sum: Sum($N), upper := false) -> string` | Lowercase hex by default, in temporary storage. |
| `write_hex :: (sum: Sum($N), into: [] u8, upper := false) -> bool` | Hex into your buffer; false if it does not fit (`2 * N` bytes). |
| `from_hex :: (text: string) -> Sum($N), bool` | Strict: exact length, hex digits only, either case. |

### Fast hashes for tables: `(key) -> u64`

A second, smaller shape for hash tables and anything that wants a quick 64-bit number. Each is a plain procedure you can
name directly (`hash = fx_hash`), with overloads for integers, strings and byte views. None is for security.

| Signature | Doc |
| --- | --- |
| `fx_hash :: (key: u64) -> u64`, `(key: string) -> u64`, `(key: [] u8) -> u64` | A multiply-and-rotate hash: the cheapest, good for integers and short keys. Also overloads for the other integer widths. |
| `xxh3 :: (key: u64) -> u64`, `(key: string) -> u64`, `(key: [] u8) -> u64` | XXH3 64-bit: fast on long strings. |
| `xxh64 :: (key: ...) -> u64` | XXH64, for results that must match other programs. |
| `fnv1a :: (key: ...) -> u64` | FNV-1a 64-bit: tiny, for short strings. |
| `meow :: (key: ...) -> u64` | Meow, folded to 64 bits: for large byte views. |
| `combine :: (a: u64, b: u64) -> u64` | Mixes two hashes, for struct and tuple keys. |

These and the `Algorithm` forms agree: `xxh3(bytes)` equals the integer value of `checksum(.XXH3, bytes)`.

### `Hash_Map` change

`Extensions/Hash_Map` moves onto these, as part of the Digest merge (after `Md5` lands):

- Its `hash` parameter becomes `(Key) -> u64`. The map uses all 64 bits: the low bits pick the slot and the top seven
  bits are the tag, instead of spreading a `u32`.
- Defaults: integers and pointers use `fx_hash`, strings use `xxh3`, other keys fall back to hashing the bytes. The map
  no longer calls the public `Hash.get_hash`.
- Overrides keep working: `Hash_Map.Map(Point, int, hash = point_hash)`, or `hash = fx_hash` for a key type it covers.
  The doc comment gets an example of each (a custom key, and a named fast hash).
- Our own callers (`Archive`, `Protobuf`, the map tests) and the docs are updated in the same change. Breaking the old
  `u32` signature is accepted.

### Targets

Hash instructions are picked when the program is compiled, from the target's features, never by testing the CPU while
running. A target without them uses the portable code; the result is identical. The keyed parts need the vendored
mbedTLS. Where it does not build, `hmac`, `hkdf` and `equal` are a compile error ("Extensions/Digest: keyed digests
need mbedTLS, which this target does not have", with a pointer to this page), never a fallback. Plain digests are
unaffected.

| Target | MD5, SHA-1, SHA-2 | Checksums, fast hashes | HMAC, HKDF, `equal` | BLAKE |
| --- | --- | --- | --- | --- |
| x86-64 native | Jai; SHA-NI when the target has it | Jai | mbedTLS | yes, if included |
| Arm64 native | Jai; Arm SHA1/SHA2/SHA512 when the target has them | Jai | mbedTLS | yes, if included |
| wasm (`-os wasm`) | Jai, portable | Jai | compile error until mbedTLS builds for wasm | compile error until its C library builds for wasm |
| Interpreter | Jai, portable | Jai | to be confirmed: works only if the interpreter can load mbedTLS, otherwise a compile error | same |

`Uuid` v3 and v5 need only MD5 and SHA-1, so they work on every target with no special treatment. `Extensions/Tls` is
already native-only, so the mbedTLS build exists there; wasm and the interpreter are checked when the work starts, and
the table is corrected from what is found.

Hash instructions are measured against the portable code in instruction and cycle counts, never wall-clock time, and
the counts go in the module's docs.

### Not in the module

The tables themselves stay in `Hash_Map`. Encryption and password hashing (slow, salted) are not digests and are not here.
`Uuid` and `Postgres` call `Digest` for their MD5 and SHA-1 needs. Published vectors (RFC 1321, FIPS 180, RFC 2104,
RFC 5869, the BLAKE2 and BLAKE3 reference vectors, the xxHash and Meow reference outputs) move to `Digest`'s tests as
they are, with the interpreter and wasm variants.

## Order of work

1. **`File`** (files and directories) (needs `File_Ops`, `Directory_List` on main).
2. **`Digest`** (needs `Md5` on main). In order: the Jai checksums and fast hashes; MD5, SHA-1 and SHA-2 in Jai with the NIST and RFC vectors, then the SHA-NI and Arm paths with instruction counts for both; add the mbedTLS (MAC, key derivation, constant-time compare) and BLAKE headers to Bindings_Generator and regenerate; HMAC, HKDF and `equal` over them with the target errors; move `Md5` in and its vectors; the `Hash_Map` switch to `u64`; update callers.
3. `Text`, then `System`, then `Sorting`.

Each step moves the code, deletes the old modules, moves every example, doc, test and doc comment, removes the deleted
names from `crates/jacket/src/doc/since.tsv`, updates `stdlib/Extensions/README.md`, and adds one CHANGELOG line.

## Status

- Audit: done.
- `File`: done and merged. `File_Ops`, `Directory_List`, `File_Map` and `Environment`'s `temp_directory` are deleted, and
  every example, doc, test and doc comment that used them is moved. Run on Linux natively and in the interpreter, in the
  interpreter's wasm sandbox, and type-checked for Windows, macOS, Android and wasm. Not run on Windows, macOS or under a
  real wasm runtime (see file.md).
- `File`, later batches: `glob`, `glob_match`, `home_directory`, `config_directory`, `cache_directory`, `executable_path`,
  `set_modified`, `set_permissions`, `same_file`, `Info.permissions`, and `copy` keeping permissions. The interpreter
  sandbox gained `chmod` permission bits and `utimensat`, each with its own `fix(jaic)` commit. Links are in (`make_link`, `make_hard_link`, `read_link`), with a symlink model in the sandbox.
  **Not built:** `disk_space` and advisory `lock`. The generated POSIX bindings declare `statvfs` and `flock` only as
  structs: the C function and the struct share a name and the generator keeps the struct, on every platform (macOS has
  no `statvfs` at all). They need the function declarations generated from the real headers through Bindings_Generator,
  which cannot run here (its libclang bindings are not built).
- `Digest`: the Jai part is done and merged. `Md5` and `Meow_Portable` are deleted and `Uuid`, `Postgres`, chip8 and the
  `meow_hash` tests use `Digest`. `Hash_Map` takes a `u64` hash and defaults to `fx_hash` (integers, enums, bools,
  pointers) and `xxh64` (strings). What is in: MD5, SHA-1, SHA-224/256/384/512, SHA-512/256, CRC-32, CRC-32C, Adler-32,
  FNV-1a (32, 64), xxHash (32, 64), `meow_lanes`, the fast hashes, hex text, file digests. Differences from the surface
  above: `Meow` is a one-shot `meow_lanes` (and `meow`), not an `Algorithm`; `size_of` is `digest_size` (the name is
  taken); `equal_bytes` is a plain compare; `digest_file` returns an `Fs_Failure`; `Hasher` is checked against use after
  `finish`. Vectors: SHA and MD5 against Python's hashlib at 21 lengths around the block sizes plus FIPS and RFC examples;
  CRC, Adler, FNV and xxHash against the published check values and by splitting every input at every point.
  **Not built, and why:**
  - HMAC, HKDF and constant-time `equal`: they need mbedTLS headers. The only source is the GitHub archive named in
    `corpus/bindings/libraries.json`, which this environment's network refuses (403 from `github.com` and
    `codeload.github.com`). Also, Bindings_Generator cannot run here (`libclang` bindings are not built), and
    `Extensions/Tls` binds mbedTLS by hand, so the generated bindings the plan asks for do not exist yet.
  - SHA-NI and Arm SHA paths: the compiler gives Jai no compile-time test for target features (only `CPU`, and
    `#target_features` with runtime `pick_target`, which tests the CPU while running). That needs a decision: a
    compile-time feature constant in the compiler, or an explicit module parameter.
  - BLAKE2 and BLAKE3 (official C libraries, same blocked host). XXH3-64 is now in as the one-shot `xxh3`; no streaming
    `Algorithm` entry. Vectors: the xxHash sanity check's own expected values (`cli/xsum_sanity_check.c`, fetched from
    `raw.githubusercontent.com`) at 14 lengths across every size class and the stripe-loop edge cases, plus `a`, 241 and
    1024 `a`, 0..255 four times and 65536 zeros from the Python binding's tests.
  - `Hash_Map` instruction counts (callgrind, optimized build; insert N keys, then N hits, then N misses for ints; insert
    N keys then N hits for strings, whose `sprint` key building is in both columns). Before is the `u32` hash with the
    old `hash_text`, after is the `u64` hash with `fx_hash` and `xxh64`:

    | Keys | N | Before | After | Change |
    | --- | --- | --- | --- | --- |
    | int | 1,000 | 562,576 | 538,477 | -4.3% |
    | int | 100,000 | 25,962,692 | 23,916,750 | -7.9% |
    | int | 1,000,000 | 276,739,182 | 255,200,868 | -7.8% |
    | string | 1,000 | 2,135,725 | 2,415,406 | +13.1% |
    | string | 100,000 | 190,919,489 | 209,795,219 | +9.9% |
    | string | 1,000,000 | 1,940,718,397 | 2,181,217,078 | +12.4% |

    Integer keys got cheaper; string keys cost about a tenth more instructions, the price of `xxh64`'s quality over the
    old string hash. Strings now default to `xxh3` (reads are single loads on x86-64 and Arm64, byte-swap without a loop).
    Re-measured, same programs, strings: 1,000 keys 2,252,331 (+5.5% over before); 100,000 keys 200,362,143 (+4.9%);
    1,000,000 keys 2,153,727,102 (+11.0%). Better than `xxh64` (+13.1%, +9.9%, +12.4%) at 1,000 and 1,000,000 keys, but
    not as cheap as the old string hash. The rest is the 64 by 64 to 128 bit multiply: the language has no widening
    multiply, so each fold is four 32-bit multiplies. A compiler intrinsic for it would close the gap. `fx_hash` on
    strings was dearer still (2,327,671,080 at 1,000,000).
- `Text`: done. See [text](text.md) for the shipped surface: UTF-8, search, `trim`, `split`, `join`, `replace`, `repeat`,
  ASCII case, `equal_fold`, strict `parse_int` and `format_int` in bases 2 to 36.
- `System`: done as built, see [system](system.md): environment variables, `run` with `Run_Result`, `succeeded`,
  `free_run`, `host_name`, `user_name`. Not built: process input and pipes (use `Process`), processor count (in `Io`).
  `Environment` is deleted; `Extensions/UI` and the Bindings_Generator tests import `System`.
- Not yet: HMAC, HKDF, constant-time `equal`, XXH3 and BLAKE (the orchestrator does mbedTLS on the Mac).
- SHA-NI and Arm SHA with run-time dispatch: not built. `#asm` is lowered to ordinary IR (see `docs/compiler/asm.md`),
  so it would not use the real instructions; this needs compiler intrinsics.
