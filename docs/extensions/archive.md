# Archive

`Extensions/Archive` reads and writes ZIP, TAR and gzip-wrapped TAR. It indexes bounded metadata separately from payloads and rejects links and unsafe paths on extraction.

```jai
#import "Extensions/Archive";

items := Archive_Item.[.{ name = "hello.txt", data = cast([] u8) "hello" }];
bytes, error := encode_archive(items, .ZIP);
assert(error.kind == .NONE);
defer free(bytes.data);
archive, failure := read_archive(bytes, .ZIP);
assert(failure.kind == .NONE);
defer free_archive(*archive);
entry, entry_error := read_entry(*archive, 0);
assert(entry_error.kind == .NONE);
defer free_archive(*entry);
```

## Compared with Zip_File_Directory

The standard library's `Zip_File_Directory` lists the central directory of a classic ZIP file and nothing else. Archive covers the same ground and more.

| Feature | Zip_File_Directory | Extensions/Archive |
| --- | --- | --- |
| Formats | classic ZIP | ZIP, ZIP64, TAR and gzip TAR |
| Input | a file path | a byte view or a seekable source |
| Entry contents | not read | `read_entry` and `copy_entry` decode stored and DEFLATE entries and check the CRC |
| Writing and extracting | no | `encode_archive`, `write_archive` and `extract` |
| Hostile input | the directory is bounds-checked | the same, plus `Archive_Limits` on sizes and compression ratio |
| Failure | `false` | an error with a kind and a message |

## Reading an archive

`read_archive` takes a byte view or an `Archive_Source`, a read-at callback over a seekable source of known size. Short reads are supported.

- The source must stay unchanged and alive until you release the index and every borrowed entry view.
- An index owns its names and link targets. Entries and internal fields are read-only.
- `read_entry` verifies the ZIP CRC and the exact decoded size.
- Stored entries read from a byte view borrow the input. Entries read from a seekable source allocate only their payload.
- `copy_entry` sends stored data to an `Archive_Writer` in 64 KiB pieces.
- `free_archive` releases indexes, entry results and error entry names (owned copies). Error messages are static.

Decoding is bounded but not incremental. A DEFLATE entry buffers its compressed and decoded bytes, because Deflate has no incremental public codec. Gzip TAR buffers the decoded container.

### ZIP

- Parsing follows the central directory, checks local names, sizes, CRC fields and data descriptors, and supports ZIP64 directory and entry fields. A header with more than one ZIP64 extra record is `INVALID`.
- Stored entries and raw DEFLATE are supported.
- Names are UTF-8 when bit 11 is set and CP437 otherwise.
- Overlapping local records are rejected before any payload is expanded.
- Encryption, other compression methods and multi-disk archives return `UNSUPPORTED`.
- ZIP timestamps are not decoded.

### TAR

- Supported: ustar prefixes, pax `path`, `linkpath`, `size` and fractional `mtime`, and GNU long names and links.
- Unknown pax keys are ignored. GNU sparse keys are rejected.
- Global pax values apply to the entries after them.
- An empty pax value deletes the keyword. In a global header it forgets the earlier global value. In a local header it also hides the global value for that entry, so the header block field is used.
- Header-only links, directories and device entries do not consume a declared payload. Special files can be listed but not extracted.

## Writing an archive

`write_archive` takes byte views, writes to an `Archive_Writer` without seeking and uses ZIP data descriptors. It buffers one compressed entry and the central directory. `encode_archive` buffers the whole output and returns bytes you own; release them with `free(bytes.data)`.

TAR writers emit ustar and use pax for long paths and large sizes. Long link targets and timestamps outside the ustar range are rejected.

`Archive_Writer` is a pointer plus a `write_proc(data, bytes) -> bool`, so it needs no I/O layer. To write to an `Extensions/Io` file or socket, forward to `Io.write` from your own `write_proc`. The `Archive_Writer` doc comment has an example.

## Safe extraction

`extract(*archive, dest_dir, limits)` unpacks an archive into an existing directory.

- On macOS and Linux it pins directory descriptors and uses `openat` with `O_NOFOLLOW`. Created files use `O_EXCL`, so existing files are never replaced and existing symlinks cannot redirect traversal.
- Other operating systems, wasm included, return `UNSUPPORTED` before writing.
- Symlinks, hardlinks and special files are rejected.
- Before creating anything, preflight rejects absolute paths, backslashes, UNC paths, colons and drive letters, NULs, `..` components, duplicate normalized paths and files used as parent directories. It also rechecks the limits.
- Failures name the entry when one is known.
- Nested archives are not unpacked.

A failure can leave earlier files or a partial current file behind, so extract into a new directory and discard it on failure.

## Limits

Every reader and writer takes `Archive_Limits`.

| Limit | Default |
| --- | --- |
| Archive input or output | 1 GiB |
| Metadata | 16 MiB |
| Entries | 100,000 |
| Bytes per entry | 256 MiB |
| Total decoded payload | 1 GiB |
| Compression ratio | 1,000 |

Limits are nonnegative, and the ratio must be positive. Raise them only for trusted large archives. Gzip decoding bounds the decoded TAR container by the archive and total limits.

## WebAssembly

Everything that works on byte buffers works on wasm for ZIP, TAR and gzip TAR: reading, `read_entry`, `copy_entry`, `encode_archive`, and `write_archive` with your own `Archive_Writer`. `extract` compiles but returns `UNSUPPORTED`, as on Windows, because it needs POSIX directory handles.

## Changing it

`module.jai` holds the public API and ownership rules. `zip.jai` validates ZIP records, `tar.jai` interprets TAR metadata, `write.jai` encodes both formats and `extract.jai` handles filesystem containment.

- Keep arithmetic range checks before slices and allocations.
- Add malformed-input and counting-allocator tests before changing parser behavior.
- Incremental DEFLATE belongs in Deflate before Archive can expose it.

Tests that touch files (`tests/extraction.jai`, `tests/conformance.jai`, `tests/io-writer.jai`) are skipped on wasm; everything else runs under `jacket test --interp -- -os=wasm`. In `tests/extraction.jai`, tests that expect files on disk run only on macOS and Linux, and Windows runs `extract_unsupported` instead.

Fetch the Go fixtures into `target/archive-conformance/` (`tools/portable/build_portable.py data` fetches them too), then test.

```sh
export PYTHONPATH=tools
python3 tools/archive_conformance/fetch.py
jacket test --path stdlib/Extensions/Archive
python3 tools/archive_conformance/differential.py          # add --bench for the Python comparison
```

The pinned download contains [Go's ZIP/TAR fixture directories](https://github.com/golang/go/tree/go1.23.0/src/archive), covered by Go's BSD license. Only fixture files are unpacked, into `target/`.

- `tests/conformance.jai` records expected errors, entry counts and aggregate payload checksums per archive.
- `test-badbase.zip` is rejected for its incorrect directory size. Go tolerates it.
- Sparse TAR and the bzip2-wrapped fixture are excluded, as are PNG and text payload resources.
- The Python differential test checks content and names in both directions, including forced ZIP64 streaming descriptors and fractional pax times.
- The benchmark compares in-memory indexing and filesystem extraction of identical archives. Build and input loading are outside the timed region.

Dependencies:

- `Extensions/Deflate` for raw DEFLATE, gzip and CRC-32.
- `Extensions/Hash_Map` for extraction preflight.
- `Unicode` for strict UTF-8, and `Sort` for overlap validation.
- POSIX directory-relative filesystem operations for extraction.
- Python's standard library and `tools/toolkit/download.py` for conformance fetching, differential validation and benchmark comparison.

Run benchmarks with `jacket bench --path stdlib/Extensions/Archive`. Cases live in `benches/`: setup goes before the `for b` loop, and inputs and results use `black_box`. Prepare the shared ZIP and TAR payloads with `PYTHONPATH=tools python3 tools/portable/build_portable.py data`. Indexing and extraction are separate cases, and extraction includes removing its output after each sample.
