# Archive

`Extensions/Archive` reads and writes ZIP, TAR and gzip-wrapped TAR. It indexes bounded metadata separately from payloads and extracts into a folder without following or creating a link that leaves it.

```jai
#import "Extensions/Archive";

items := Archive_Item.[.{ name = "hello.txt", data = cast([] u8) "hello" }];
bytes, error := encode_archive(items, .ZIP);
assert(error.kind == .NONE);
defer free(bytes.data);
archive, failure := read_archive(bytes, .ZIP);
assert(failure.kind == .NONE);
defer free(*archive);
entry, entry_error := read_entry(*archive, 0);
assert(entry_error.kind == .NONE);
defer free(*entry);
```

## Reading an archive

`read_archive` takes a byte view or an `Archive_Source`, a read-at callback over a seekable source of known size. Short reads are supported.

- The source must stay unchanged and alive until you release the index and every borrowed entry view.
- An index owns its names and link targets. Entries and internal fields are read-only.
- `read_entry` and `copy_entry` take an entry index or a name; `find_entry` returns the index of a name, or -1. `read_entry` verifies the ZIP CRC and the exact decoded size.
- Stored entries read from a byte view borrow the input. Entries read from a seekable source allocate only their payload.
- `copy_entry` sends stored data to an `Archive_Writer` in 64 KiB pieces.
- `free` releases indexes and entry results. An `Archive_Error` owns nothing: its message is static and its entry name is in temporary storage. `error_text` renders both.
- `read_archive` finds the format from the first bytes (ZIP, gzip or TAR) unless you pass one. `for entry, index: archive` visits every entry.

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

`extract(*archive, dest_dir, limits, strip_components)` unpacks an archive into an existing directory.

- On macOS and Linux it pins directory descriptors and uses `openat` with `O_NOFOLLOW`. Created files use `O_EXCL`, so existing files are never replaced and existing symlinks cannot redirect traversal.
- On Windows the same checks are made with `Extensions/File` calls just before each write, so the folder must not be changed by another program during the call; creating a link needs the right to make one. Wasm returns `UNSUPPORTED` before writing.
- A symlink must be relative and stay inside the folder when read from where it is; a hard link must name a file entry that comes earlier. Nothing may be placed below a link. Absolute or escaping links, special files and any other unsafe entry fail with `PATH` before anything is written.
- `strip_components` drops leading folders from names and link targets, as `tar --strip-components` does. Files get the permission bits of a TAR entry (`Archive_Entry.mode`, at most `0o777`).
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

Everything that works on byte buffers works on wasm for ZIP, TAR and gzip TAR: reading, `read_entry`, `copy_entry`, `encode_archive`, and `write_archive` with your own `Archive_Writer`. `extract` compiles but returns `UNSUPPORTED`: it needs a file system.
